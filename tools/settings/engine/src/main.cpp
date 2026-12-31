// Reads the menus of mods that keep their settings in the save, and sets in every save what the user chose.
// SPDX-License-Identifier: GPL-3.0-only
// The extra permissions in EXCEPTIONS.md count too, see README.md.
#include "RE/Skyrim.h"
#include "SKSE/SKSE.h"

#include "session.h"

#include <spdlog/sinks/ostream_sink.h>

#include <chrono>
#include <climits>
#include <condition_variable>
#include <filesystem>
#include <format>
#include <fstream>
#include <map>
#include <memory>
#include <mutex>
#include <set>
#include <sstream>
#include <thread>

#undef GetObject

namespace
{
	using namespace std::chrono_literals;
	using atrium::Lines;
	using atrium::Verdict;
	using Clock = std::chrono::steady_clock;
	using Object = RE::BSTSmartPointer<RE::BSScript::Object>;
	using VM = RE::BSScript::Internal::VirtualMachine;
	using Function = RE::BSScript::IFunction;

	constexpr auto kMenus = "Data/SKSE/Plugins/AtriumSettings.menus.txt";
	constexpr auto kWishes = "Data/SKSE/Plugins/AtriumSettings.txt";

	// Half a second each, and only while the game goes on.
	constexpr int kPatience = 40, kBetween = 10, kNewCharacter = 1200;

	// The museum in Legacy of the Dragonborn. Not settings, but thousands of things to find, and it takes minutes.
	constexpr std::array<std::string_view, 1> kNoSettings{ "dbm_dynamicmcmscript" };

	// One thread of our own does the work and waits for the scripts. All that touches the game runs in its main thread.
	std::mutex              lock;
	std::condition_variable wake;

	// All of these are behind `lock`.
	unsigned                            game = 0;
	bool                                playing = false;
	bool                                journal = false;
	bool                                journal_closed = false;
	int                                 closed_at = 0;
	int                                 new_character = 0;
	int                                 beats = 0;
	Clock::time_point                   last_beat;
	std::map<std::string, atrium::Menu> touched;
	struct
	{
		RE::VMHandle             menu = 0;
		bool                     yes = false;
		std::vector<std::string> entries;
	} asked;

	std::vector<std::string> others;

	std::string string(const RE::BSScript::Variable* a_variable)
	{
		return a_variable && a_variable->IsString() ? std::string{ a_variable->GetString() } : std::string{};
	}

	template <class T, class F>
	std::vector<T> array(const RE::BSScript::Variable* a_variable, F a_get)
	{
		std::vector<T> all;
		if (a_variable && a_variable->IsArray() && !a_variable->IsNoneArray()) {
			const auto items = a_variable->GetArray();
			for (std::uint32_t i = 0; items && i < items->size(); ++i) {
				all.push_back(a_get((*items)[i]));
			}
		}
		return all;
	}

	std::vector<std::string> strings(const RE::BSScript::Variable* a_variable)
	{
		return array<std::string>(a_variable, [](const auto& each) { return string(&each); });
	}

	std::vector<float> floats(const RE::BSScript::Variable* a_variable)
	{
		return array<float>(a_variable, [](const auto& each) { return each.IsFloat() ? each.GetFloat() : 0.0f; });
	}

	std::vector<int> ints(const RE::BSScript::Variable* a_variable)
	{
		return array<int>(a_variable, [](const auto& each) { return each.IsInt() ? static_cast<int>(each.GetSInt()) : 0; });
	}

	Object object(const RE::BSScript::Variable* a_variable)
	{
		return a_variable && a_variable->IsObject() && !a_variable->IsNoneObject() ? a_variable->GetObject() : Object{};
	}

	bool is(const RE::BSScript::Object& a_object, std::string_view a_class)
	{
		for (auto type = a_object.GetTypeInfo(); type; type = type->GetParent()) {
			if (const auto name = type->GetName(); name && atrium::lower(name) == a_class) {
				return true;
			}
		}
		return false;
	}

	std::string script_of(const RE::BSScript::Object& a_object)
	{
		const auto type = a_object.GetTypeInfo();
		const auto name = type ? type->GetName() : nullptr;
		return name ? name : "";
	}

	// The page that is open in this menu.
	atrium::Raw raw_of(const RE::BSScript::Object& a_menu)
	{
		atrium::Raw raw{ ints(a_menu.GetVariable("_optionFlagsBuf")), strings(a_menu.GetVariable("_textBuf")),
			strings(a_menu.GetVariable("_strValueBuf")), floats(a_menu.GetVariable("_numValueBuf")) };
		for (auto& text : raw.texts) {
			text = atrium::utf8(text);
		}
		for (auto& text : raw.strings) {
			text = atrium::utf8(text);
		}
		return raw;
	}

	void answer(bool a_yes)
	{
		if (const auto source = SKSE::GetModCallbackEventSource()) {
			const SKSE::ModCallbackEvent event{ "SKICP_messageDialogClosed", "", a_yes ? 1.0f : 0.0f, nullptr };
			source->SendEvent(&event);
		}
	}

	// The entries of a list and the questions of a menu go to the journal only, which is closed. So we look at what
	// the script of the menu we have open sends there, and change nothing about it.
	void look(const RE::BSScript::Stack* a_stack)
	{
		const auto frame = a_stack ? a_stack->top : nullptr;
		const auto caller = frame ? frame->previousFrame : nullptr;
		const auto menu = caller && frame->size >= 3 ? object(&caller->self) : Object{};
		if (!menu) {
			return;
		}
		const std::scoped_lock guard{ lock };
		if (!asked.menu || menu->GetHandle() != asked.menu) {
			return;
		}
		const auto page = frame->GetPageForFrame();
		const auto target = string(&frame->GetStackFrameVariable(1, page));
		if (target.ends_with(".setMenuDialogOptions")) {
			asked.entries = strings(&frame->GetStackFrameVariable(2, page));
		} else if (target.ends_with(".showMessageDialog")) {
			SKSE::GetTaskInterface()->AddTask([yes = asked.yes] { answer(yes); });
		}
	}

	using Call = Function::CallResult(Function*, const RE::BSTSmartPointer<RE::BSScript::Stack>&, RE::BSScript::ErrorLogger*, VM*, bool);

	std::array<std::uintptr_t, 0x18> table;
	Call*                            invoke = nullptr;

	Function::CallResult look_and_invoke(Function* a_this, const RE::BSTSmartPointer<RE::BSScript::Stack>& a_stack,
		RE::BSScript::ErrorLogger* a_logger, VM* a_vm, bool a_tasklets)
	{
		look(a_stack.get());
		return invoke(a_this, a_stack, a_logger, a_vm, a_tasklets);
	}

	// Only this one function of SKSE gets a table of its own, so all others stay as they are.
	bool look_at_invoke()
	{
		static const Function* known = nullptr;

		RE::BSTSmartPointer<RE::BSScript::ObjectTypeInfo> type;
		if (const auto vm = VM::GetSingleton(); !vm || !vm->GetScriptObjectType1("UI", type) || !type) {
			return false;
		}
		const auto functions = type->GetGlobalFuncIter();
		for (std::uint32_t i = 0; i < type->GetNumGlobalFuncs(); ++i) {
			const auto function = functions[i].func.get();
			if (!function || !function->GetIsNative() || std::string_view{ function->GetName() } != "InvokeStringA") {
				continue;
			}
			// Somebody else can have changed it after us, and calls us then. Once more would go in a circle.
			if (function == known) {
				return true;
			}
			if (known) {
				return false;
			}
			auto& now = *reinterpret_cast<std::uintptr_t**>(function);
			// The one before the first says what class it is.
			std::copy_n(now - 1, table.size(), table.begin());
			constexpr std::size_t call = 1 + 0x0F;
			invoke = reinterpret_cast<Call*>(table[call]);
			table[call] = reinterpret_cast<std::uintptr_t>(&look_and_invoke);
			now = table.data() + 1;
			known = function;
			return true;
		}
		return false;
	}

	bool is_paused()
	{
		const auto ui = RE::UI::GetSingleton();
		return !ui || ui->GameIsPaused() || ui->IsMenuOpen(RE::LoadingMenu::MENU_NAME) || ui->IsMenuOpen(RE::MainMenu::MENU_NAME);
	}

	void beat()
	{
		const bool             paused = is_paused();
		const auto             now = Clock::now();
		const std::scoped_lock guard{ lock };
		if (now - last_beat >= 450ms) {
			last_beat = now;
			beats += paused ? 0 : 1;
			new_character -= !paused && new_character > 0 ? 1 : 0;
		}
	}

	// Everything that waits, for one loaded save.
	class Waiting
	{
	public:
		explicit Waiting(unsigned a_game) :
			mine(a_game)
		{}

		bool is_over() const { return !playing || game != mine; }

		// False if it took too long. The journal ends it too, but not while a menu is being closed.
		template <class F>
		bool until(F a_done, int a_beats, bool a_with_journal)
		{
			std::unique_lock guard{ lock };
			const auto       start = beats;
			while (!a_done()) {
				if (is_over() || (journal && !a_with_journal)) {
					throw atrium::Stopped{};
				}
				if (beats - start >= a_beats) {
					return false;
				}
				if (wake.wait_for(guard, 500ms) == std::cv_status::timeout) {
					guard.unlock();
					SKSE::GetTaskInterface()->AddTask(beat);
					guard.lock();
				}
			}
			return true;
		}

		// Runs it in the main thread, but never in another save.
		template <class F>
		auto on_main(F a_do, bool a_with_journal = false)
		{
			using T = decltype(a_do());
			const auto result = std::make_shared<std::optional<T>>();
			SKSE::GetTaskInterface()->AddTask([this_game = mine, a_do, result] {
				{
					const std::scoped_lock guard{ lock };
					if (!playing || game != this_game) {
						return;
					}
				}
				auto                   value = a_do();
				const std::scoped_lock guard{ lock };
				*result = std::move(value);
				wake.notify_all();
			});
			if (!until([&] { return result->has_value(); }, kPatience, a_with_journal)) {
				throw atrium::Silent{};
			}
			const std::scoped_lock guard{ lock };
			return std::move(**result);
		}

	private:
		unsigned mine;
	};

	class Done : public RE::BSScript::IStackCallbackFunctor
	{
	public:
		explicit Done(std::shared_ptr<bool> a_done) :
			done(std::move(a_done))
		{}

		void operator()(RE::BSScript::Variable) override
		{
			const std::scoped_lock guard{ lock };
			*done = true;
			wake.notify_all();
		}
		// The save gets nothing of ours.
		bool CanSave() const override { return false; }
		void SetObject(const Object&) override {}

	private:
		std::shared_ptr<bool> done;
	};

	// A menu that SkyUI knows.
	struct Found
	{
		RE::VMHandle handle = 0;
		std::string  script, plugin, title;
		std::size_t  pages = 0;
	};

	Object object_of(const Found& a_menu)
	{
		Object     object;
		const auto vm = VM::GetSingleton();
		return vm && vm->FindBoundObject(a_menu.handle, a_menu.script.c_str(), object) ? object : Object{};
	}

	// The arguments of a function that takes one number.
	auto number(int a_number)
	{
		return [a_number] { return RE::MakeFunctionArguments(static_cast<std::int32_t>(a_number)); };
	}

	class Script : public atrium::Script
	{
	public:
		Script(Waiting& a_waiting, const Found& a_menu) :
			waiting(a_waiting), menu(a_menu)
		{}

		~Script() override
		{
			const std::scoped_lock guard{ lock };
			asked = {};
		}

		void agree(bool a_yes) override
		{
			const std::scoped_lock guard{ lock };
			asked.menu = menu.handle;
			asked.yes = a_yes;
		}

		void open() override { call("OpenConfig"); }
		void close() override { call("CloseConfig", [] { return RE::MakeFunctionArguments(); }, true); }

		std::vector<std::string> pages() override
		{
			names = value([](const auto& object) { return strings(object.GetProperty("Pages")); });
			auto all = names;
			for (auto& page : all) {
				page = atrium::utf8(page);
			}
			return all;
		}

		void page(const std::string&, int a_number) override
		{
			// The name as the script has it, not as we write it down.
			const auto at = static_cast<std::size_t>(a_number);
			call("SetPage", [name = a_number >= 0 && at < names.size() ? names[at] : "", a_number] {
				return RE::MakeFunctionArguments(RE::BSFixedString{ name }, static_cast<std::int32_t>(a_number));
			});
		}

		atrium::Raw raw() override
		{
			auto raw = value([](const auto& object) { return raw_of(object); });
			// Somebody else has closed the menu.
			if (raw.flags.size() < 128) {
				throw atrium::Silent{};
			}
			return raw;
		}

		Slider slider(int a_at) override
		{
			call("RequestSliderDialogData", number(a_at));
			auto all = value([](const auto& object) { return floats(object.GetVariable("_sliderParams")); });
			all.resize(5);
			return { all[1], all[2], all[3], all[4] };
		}

		List list(int a_at) override
		{
			{
				const std::scoped_lock guard{ lock };
				asked.entries.clear();
			}
			call("RequestMenuDialogData", number(a_at));
			auto all = value([](const auto& object) { return ints(object.GetVariable("_menuParams")); });
			all.resize(2, -1);
			List list{ all[1], {} };
			{
				const std::scoped_lock guard{ lock };
				list.entries = asked.entries;
			}
			for (auto& entry : list.entries) {
				entry = atrium::utf8(entry);
			}
			return list;
		}

		int color(int a_at) override
		{
			call("RequestColorDialogData", number(a_at));
			auto all = value([](const auto& object) { return ints(object.GetVariable("_colorParams")); });
			all.resize(2, -1);
			return all[1];
		}

		void input(int a_at) override { call("RequestInputDialogData", number(a_at)); }

		void accept_slider(float a_value) override
		{
			call("SetSliderValue", [a_value] { return RE::MakeFunctionArguments(float{ a_value }); });
		}
		void accept_list(int a_entry) override { call("SetMenuIndex", number(a_entry)); }
		void accept_color(int a_value) override { call("SetColorValue", number(a_value)); }
		void accept_input(const std::string& a_text) override
		{
			call("SetInputText", [a_text] { return RE::MakeFunctionArguments(RE::BSFixedString{ a_text }); });
		}
		void press(int a_at) override { call("SelectOption", number(a_at)); }
		void key(int a_at, int a_key) override
		{
			// Two mods on one key are shown in Atrium, so nobody is asked about it here.
			call("RemapKey", [a_at, a_key] {
				return RE::MakeFunctionArguments(static_cast<std::int32_t>(a_at), static_cast<std::int32_t>(a_key), RE::BSFixedString{ "" },
					RE::BSFixedString{ "" });
			});
		}

	private:
		Waiting&                 waiting;
		Found                    menu;
		std::vector<std::string> names;

		template <class F>
		auto value(F a_get)
		{
			return waiting.on_main([menu = menu, a_get] {
				const auto object = object_of(menu);
				return object ? a_get(*object) : decltype(a_get(*object)){};
			});
		}

		void call(const char* a_function)
		{
			call(a_function, [] { return RE::MakeFunctionArguments(); });
		}

		template <class F>
		void call(const char* a_function, F a_arguments, bool a_with_journal = false)
		{
			const auto done = std::make_shared<bool>(false);
			const auto called = waiting.on_main(
				[menu = menu, a_function, a_arguments, done] {
					auto       object = object_of(menu);
					const auto vm = VM::GetSingleton();
					if (!object || !vm) {
						return false;
					}
					RE::BSTSmartPointer<RE::BSScript::IStackCallbackFunctor> callback{ new Done(done) };
					return vm->DispatchMethodCall1(object, a_function, a_arguments(), callback);
				},
				a_with_journal);
			if (!called || !waiting.until([&] { return *done; }, kPatience, a_with_journal)) {
				SKSE::log::warn("{}: {} did not answer.", menu.script, a_function);
				throw atrium::Silent{};
			}
		}
	};

	Object manager()
	{
		const auto data = RE::TESDataHandler::GetSingleton();
		const auto quest = data ? data->LookupForm<RE::TESQuest>(0x802, "SkyUI_SE.esp") : nullptr;
		const auto vm = VM::GetSingleton();
		const auto policy = vm ? vm->GetObjectHandlePolicy() : nullptr;
		Object     object;
		if (quest && policy) {
			vm->FindBoundObject(policy->GetHandleForObject(RE::TESQuest::FORMTYPE, quest), "SKI_ConfigManager", object);
		}
		return object;
	}

	// Without those of MCM Helper, which Atrium reads from their files. Nothing if this is not the time.
	std::optional<std::vector<Found>> find_menus()
	{
		std::vector<Found> all;
		const auto         skyui = manager();
		const auto         policy = VM::GetSingleton()->GetObjectHandlePolicy();
		if (!skyui || !policy || is_paused()) {
			return std::nullopt;
		}
		// After the journal was closed, SkyUI still has to close the last menu. In a save that was made in the
		// journal, it stays open, and that means nothing.
		if (object(skyui->GetVariable("_activeConfig"))) {
			const std::scoped_lock guard{ lock };
			if (closed_at && beats - closed_at < kBetween) {
				return std::nullopt;
			}
		}
		const auto menus = array<Object>(skyui->GetVariable("_modConfigs"), [](const auto& each) { return object(&each); });
		for (const auto& menu : menus) {
			if (!menu || is(*menu, "mcm_configbase")) {
				continue;
			}
			Found      found{ menu->GetHandle(), script_of(*menu), {}, atrium::utf8(string(menu->GetProperty("ModName"))) };
			const auto form = policy->GetObjectForHandle(RE::TESQuest::FORMTYPE, found.handle);
			const auto file = form ? form->GetFile(0) : nullptr;
			if (!file || found.script.empty() || std::ranges::contains(kNoSettings, atrium::lower(found.script))) {
				continue;
			}
			found.plugin = atrium::utf8(std::string{ file->GetFilename() });
			found.pages = strings(menu->GetProperty("Pages")).size();
			all.push_back(std::move(found));

			// A save made while a menu asked something still waits for the answer.
			const auto waits = menu->GetVariable("_waitForMessage");
			if (waits && waits->IsBool() && waits->GetBool()) {
				answer(false);
			}
		}
		// One script for two menus: nobody can say which one is meant.
		std::map<std::string, int> count;
		for (const auto& menu : all) {
			++count[atrium::lower(menu.script)];
		}
		std::erase_if(all, [&](const Found& menu) { return count[atrium::lower(menu.script)] > 1; });
		return all;
	}

	std::string stamp(const Found& a_menu)
	{
		std::string text;
		for (const auto& file : { "Data/" + a_menu.plugin, "Data/Scripts/" + a_menu.script + ".pex" }) {
			std::error_code             error;
			const std::filesystem::path path{ std::u8string{ file.begin(), file.end() } };
			const auto                  size = std::filesystem::file_size(path, error);
			const auto                  time = error ? std::filesystem::file_time_type{} : std::filesystem::last_write_time(path, error);
			if (!error) {
				text += std::format("{}{:x}-{:x}", text.empty() ? "" : "-", size, time.time_since_epoch().count());
			}
		}
		return std::format("{}/{}", text, a_menu.pages);
	}

	std::optional<std::string> load(const char* a_file)
	{
		std::ifstream file{ a_file, std::ios::binary };
		if (!file) {
			return std::nullopt;
		}
		std::ostringstream text;
		text << file.rdbuf();
		return std::move(text).str();
	}

	// A new file in the place of the old one, so a crash leaves one of the two. The old one can also be in the library
	// of a mod manager, and that one stays as it is.
	void save(const char* a_file, const std::string& a_text)
	{
		const auto part = std::string{ a_file } + ".part";
		{
			std::ofstream file{ part, std::ios::binary | std::ios::trunc };
			file << a_text;
			file.close();
			if (!file) {
				SKSE::log::error("{} could not be written.", part);
				return;
			}
		}
		std::error_code error;
		std::filesystem::rename(part, a_file, error);
		if (error) {
			SKSE::log::error("{} could not be written: {}.", a_file, error.message());
		}
	}

	// Nothing if the file is damaged. It stays as it is then.
	std::optional<atrium::Wishes> load_wishes()
	{
		try {
			return Lines::read_wishes(load(kWishes).value_or(""));
		} catch (const std::runtime_error& error) {
			SKSE::log::error("Nothing is set, because {} is damaged: {}.", kWishes, error.what());
			return std::nullopt;
		}
	}

	// Where it says which menu it is at, beside the log.
	std::filesystem::path attempt_file;
	// The one at which the last game ended.
	atrium::Attempt last_attempt;

	class Attempt
	{
	public:
		explicit Attempt(const std::string& a_script) :
			now(atrium::attempt(last_attempt, a_script))
		{
			std::ofstream{ attempt_file, std::ios::trunc } << now.times << ' ' << now.script;
		}
		Attempt(const Attempt&) = delete;
		Attempt& operator=(const Attempt&) = delete;
		~Attempt()
		{
			std::error_code error;
			std::filesystem::remove(attempt_file, error);
			if (now.times > 1) {
				last_attempt = {};
			}
		}

	private:
		atrium::Attempt now;
	};

	class Game
	{
	public:
		Game(unsigned a_game, bool a_loaded) :
			waiting(a_game), loaded(a_loaded)
		{
			try {
				seen = Lines::read_menus(load(kMenus).value_or(std::string{ Lines::menus }));
			} catch (const std::runtime_error& error) {
				SKSE::log::warn("{} is made again, because it is damaged: {}.", kMenus, error.what());
			}
			changed = seen.others != others;
			seen.others = others;
		}

		// Until another save is loaded.
		void play()
		{
			waiting.until([] { return new_character <= 0; }, INT_MAX, true);
			// In a new game, SkyUI starts a moment later.
			for (int tries = 0; !waiting.on_main([] { return look_at_invoke() && manager(); }, true); ++tries) {
				if (tries == 12) {
					SKSE::log::error("SkyUI or SKSE is not as expected, so nothing is read or set.");
				}
				waiting.until([] { return false; }, tries < 12 ? kBetween : INT_MAX, true);
			}
			std::set<std::string> last;
			bool                  soon = false;
			for (int rounds = 0;;) {
				// Mods show up one after the other in the first minutes.
				waiting.until([] { return std::exchange(journal_closed, false); }, soon ? 2 : rounds < 30 ? kBetween : 6 * kBetween, true);
				waiting.until([] { return !journal; }, INT_MAX, true);
				try {
					const auto menus = waiting.on_main(find_menus);
					// SkyUI is not done yet. Whoever quits soon wants the last change to be kept too.
					soon = !menus;
					if (soon) {
						continue;
					}
					++rounds;
					// Only those that were there the last time too, so their mods are ready.
					std::vector<Found>    ready;
					std::set<std::string> now;
					for (const auto& menu : *menus) {
						now.insert(menu.script);
						if (last.contains(menu.script) && !is_left_out(menu)) {
							ready.push_back(menu);
						}
					}
					last = std::move(now);
					work(ready);
					// By now, all mods had the time to show up.
					if (rounds >= 12) {
						stop_taking();
					}
				} catch (const atrium::Stopped&) {
					// The user opened the journal. If it was another save, the next line says so.
					write();
					waiting.on_main([] { return true; }, true);
				} catch (const atrium::Silent&) {
				}
				write();
			}
		}

	private:
		Waiting               waiting;
		bool                  loaded;
		atrium::Seen          seen;
		bool                  changed = false;
		// Those that had their turn, and those of them that answered to the end.
		std::set<std::string> set, done, tried;

		void write()
		{
			if (std::exchange(changed, false)) {
				save(kMenus, Lines::write(seen));
			}
		}

		void work(const std::vector<Found>& a_menus)
		{
			for (const auto& menu : a_menus) {
				learn(menu);
			}
			std::size_t count = 0;
			if (others.empty() && !std::ranges::all_of(a_menus, [&](const auto& menu) { return set.contains(menu.script); })) {
				const auto wishes = load_wishes().value_or(atrium::Wishes{});
				for (const auto& menu : a_menus) {
					if (!set.contains(menu.script)) {
						count += set_all(menu, wishes);
						if (wishes.take && loaded) {
							take_all(menu);
						}
						set.insert(menu.script);
					}
				}
			}
			if (count) {
				const auto text = std::format("Atrium: {} {} set", count, count == 1 ? "setting" : "settings");
				waiting.on_main([text] {
					RE::SendHUDMessage::ShowHUDMessage(text.c_str());
					return true;
				});
			}
			std::size_t read = 0;
			for (const auto& menu : a_menus) {
				if (tried.contains(menu.script)) {
					continue;
				}
				if (atrium::is_known(entry(menu).stamp, stamp(menu))) {
					tried.insert(menu.script);
				} else {
					read_again(menu);
					if (++read % 10 == 0) {
						write();
					}
				}
			}
		}

		atrium::Menu& entry(const Found& a_menu)
		{
			const auto old = std::ranges::find_if(seen.menus, [&](const auto& each) { return atrium::lower(each.script) == atrium::lower(a_menu.script); });
			if (old != seen.menus.end()) {
				return *old;
			}
			seen.menus.push_back({ a_menu.script, a_menu.plugin, a_menu.title, {}, {}, {} });
			return seen.menus.back();
		}

		bool is_left_out(const Found& a_menu)
		{
			auto& known = entry(a_menu);
			if (atrium::is_bad(last_attempt, a_menu.script)) {
				last_attempt = {};
				if (auto wishes = load_wishes()) {
					atrium::leave_out(*wishes, known);
					save(kWishes, Lines::write(*wishes));
					changed = true;
					SKSE::log::warn("{}: left out from now on, because the game ended there twice.", a_menu.script);
				}
			}
			if (known.failed.size() != 1 || known.failed[0].why != Verdict::crashed) {
				return false;
			}
			const auto wishes = load_wishes();
			return wishes && atrium::is_left_out(*wishes, known);
		}

		std::size_t set_all(const Found& a_menu, const atrium::Wishes& a_wishes)
		{
			const Attempt           attempt{ a_menu.script };
			Script                  script{ waiting, a_menu };
			atrium::Session::Result result;
			try {
				result = atrium::Session{ script }.set(a_menu.script, a_wishes);
				done.insert(a_menu.script);
			} catch (const atrium::Silent&) {
				result.failed.push_back({ {}, Verdict::silent });
			}
			if (result.set || !result.failed.empty()) {
				SKSE::log::info("{}: {} set, {} not.", a_menu.script, result.set, result.failed.size());
			}
			auto& known = entry(a_menu);
			changed |= !std::ranges::equal(known.failed, result.failed, [](const auto& a, const auto& b) { return a.place == b.place && a.why == b.why; });
			known.failed = std::move(result.failed);
			return result.set;
		}

		void take_all(const Found& a_menu)
		{
			if (auto wishes = read_again(a_menu) ? load_wishes() : std::nullopt) {
				atrium::take(*wishes, entry(a_menu));
				save(kWishes, Lines::write(*wishes));
			}
		}

		void stop_taking()
		{
			if (auto wishes = load_wishes(); loaded && others.empty() && wishes && wishes->take) {
				wishes->take = false;
				save(kWishes, Lines::write(*wishes));
			}
			loaded = false;
		}

		// False if the menu did not answer, and what is known of it can be from another save.
		bool read_again(const Found& a_menu)
		{
			const Attempt attempt{ a_menu.script };
			Script        script{ waiting, a_menu };
			const auto    start = Clock::now();
			auto&      known = entry(a_menu);
			bool       answered = false;
			try {
				known.options = atrium::Session{ script }.read_all();
				std::erase_if(known.failed, [](const auto& each) { return each.why == Verdict::silent || each.why == Verdict::crashed; });
				known.stamp = stamp(a_menu);
				answered = true;
			} catch (const atrium::Silent&) {
				// Once in each game, because it takes so long.
				known.failed = { { {}, Verdict::silent } };
			}
			tried.insert(a_menu.script);
			known.plugin = a_menu.plugin;
			known.title = a_menu.title;
			changed = true;
			SKSE::log::info("{}: {} options read in {} ms.", a_menu.script, known.options.size(), (Clock::now() - start) / 1ms);
			return answered;
		}

		// What the user changed in this menu.
		void learn(const Found& a_menu)
		{
			atrium::Menu before;
			{
				const std::scoped_lock guard{ lock };
				const auto             found = touched.find(a_menu.script);
				if (found == touched.end()) {
					return;
				}
				before = found->second;
			}
			const bool answered = read_again(a_menu);
			{
				const std::scoped_lock guard{ lock };
				touched.erase(a_menu.script);
			}
			auto wishes = answered && others.empty() ? load_wishes() : std::nullopt;
			if (!wishes) {
				return;
			}
			const auto old = Lines::write(*wishes);
			atrium::remember(*wishes, before, entry(a_menu), done.contains(a_menu.script));
			if (const auto now = Lines::write(*wishes); now != old) {
				save(kWishes, now);
				SKSE::log::info("{}: what the user changed is kept.", a_menu.script);
			}
		}
	};

	void work()
	{
		for (unsigned last = 0;;) {
			bool loaded = false;
			{
				std::unique_lock guard{ lock };
				wake.wait(guard, [&] { return playing && game != last; });
				last = game;
				loaded = new_character == 0;
			}
			try {
				Game{ last, loaded }.play();
			} catch (const atrium::Stopped&) {
			} catch (const atrium::Silent&) {
				SKSE::log::error("Stopped until the next save is loaded: the game did not answer.");
			} catch (const std::exception& error) {
				SKSE::log::error("Stopped until the next save is loaded: {}.", error.what());
			}
		}
	}

	void begin(int a_new_character)
	{
		const std::scoped_lock guard{ lock };
		++game;
		playing = true;
		new_character = a_new_character;
		closed_at = 0;
		touched.clear();
		wake.notify_all();
	}

	void end()
	{
		const std::scoped_lock guard{ lock };
		playing = false;
		touched.clear();
		wake.notify_all();
	}

	class Events : public RE::BSTEventSink<RE::MenuOpenCloseEvent>, public RE::BSTEventSink<SKSE::ModCallbackEvent>
	{
	public:
		static Events* get()
		{
			static Events events;
			return &events;
		}

		RE::BSEventNotifyControl ProcessEvent(const RE::MenuOpenCloseEvent* a_event, RE::BSTEventSource<RE::MenuOpenCloseEvent>*) override
		{
			if (!a_event) {
				return RE::BSEventNotifyControl::kContinue;
			}
			if (a_event->menuName == RE::MainMenu::MENU_NAME && a_event->opening) {
				end();
			} else if (a_event->menuName == RE::JournalMenu::MENU_NAME) {
				const std::scoped_lock guard{ lock };
				journal = a_event->opening;
				journal_closed = !journal;
				closed_at = beats;
				wake.notify_all();
			} else if (a_event->menuName == RE::RaceSexMenu::MENU_NAME && !a_event->opening) {
				const std::scoped_lock guard{ lock };
				// A few seconds more, for the mods that start now.
				new_character = std::min(new_character, kBetween);
			}
			return RE::BSEventNotifyControl::kContinue;
		}

		// The user does something in a menu. At this time its script still has the page as it was before.
		RE::BSEventNotifyControl ProcessEvent(const SKSE::ModCallbackEvent* a_event, RE::BSTEventSource<SKSE::ModCallbackEvent>*) override
		{
			static constexpr std::array<std::string_view, 7> names{ "SKICP_optionSelected", "SKICP_optionDefaulted", "SKICP_keymapChanged",
				"SKICP_sliderSelected", "SKICP_menuSelected", "SKICP_colorSelected", "SKICP_inputSelected" };
			if (a_event && std::ranges::contains(names, std::string_view{ a_event->eventName })) {
				touch(static_cast<int>(a_event->numArg));
			}
			return RE::BSEventNotifyControl::kContinue;
		}

	private:
		static void touch(int a_at)
		{
			const auto skyui = manager();
			const auto menu = skyui ? object(skyui->GetVariable("_activeConfig")) : Object{};
			if (!menu || is(*menu, "mcm_configbase")) {
				return;
			}
			const auto             options = atrium::read(atrium::utf8(string(menu->GetVariable("_currentPage"))), raw_of(*menu));
			const std::scoped_lock guard{ lock };
			// Also without any option, because a button can change the others.
			auto& before = touched[script_of(*menu)];
			for (const auto& option : options) {
				if (option.at == a_at && !atrium::find(before, option.place).first) {
					before.options.push_back(option);
				}
			}
		}
	};

	// The library would open the log in a function that must not fail. A folder that nobody may write into, or a user
	// name with letters that the code page of this Windows lacks, would then end Skyrim at each start.
	void open_log()
	{
		// Our thread can still write while the game ends, so nobody closes it.
		static auto& file = *new std::ofstream;
		try {
			if (const auto folder = SKSE::log::log_directory()) {
				file.open(*folder / "AtriumSettings.log", std::ios::trunc);
				spdlog::set_default_logger(std::make_shared<spdlog::logger>("global", std::make_shared<spdlog::sinks::ostream_sink_mt>(file, true)));
				spdlog::set_pattern("[%T.%e] [%L] %v");
				attempt_file = *folder / "AtriumSettings.attempt.txt";
				std::ifstream{ attempt_file } >> last_attempt.times >> last_attempt.script;
			}
		} catch (const std::exception&) {
			// Then there is no log.
		}
	}

	// Other tools that restore settings.
	void find_others()
	{
		std::set<std::string> all;
		std::error_code       error;
		for (std::filesystem::directory_iterator file{ "Data/SKSE/Plugins", error }, last; !error && file != last; file.increment(error)) {
			try {
				const auto name = file->path().filename().u8string();
				all.insert(atrium::other({ name.begin(), name.end() }));
			} catch (const std::system_error&) {
				// A name that is no text is none of them.
			}
		}
		for (const auto file : RE::TESDataHandler::GetSingleton()->files) {
			if (file && file->compileIndex != 0xFF) {
				all.insert(atrium::other(std::string{ file->GetFilename() }));
			}
		}
		all.erase("");
		others.assign(all.begin(), all.end());
		for (const auto& other : others) {
			SKSE::log::warn("{} sets settings too, so nothing is set here.", other);
		}
	}

	void on_message(SKSE::MessagingInterface::Message* a_message)
	{
		switch (a_message->type) {
		case SKSE::MessagingInterface::kDataLoaded:
			find_others();
			RE::UI::GetSingleton()->AddEventSink<RE::MenuOpenCloseEvent>(Events::get());
			if (const auto source = SKSE::GetModCallbackEventSource()) {
				source->AddEventSink(Events::get());
			}
			std::thread{ work }.detach();
			break;
		case SKSE::MessagingInterface::kPreLoadGame:
			end();
			break;
		case SKSE::MessagingInterface::kPostLoadGame:
			begin(0);
			break;
		case SKSE::MessagingInterface::kNewGame:
			begin(kNewCharacter);
			break;
		default:
			break;
		}
	}
}

SKSEPluginLoad(const SKSE::LoadInterface* a_skse)
{
	SKSE::Init(a_skse, false);
	open_log();
	if (REL::Module::get().version() < SKSE::RUNTIME_SSE_1_6_1170) {
		SKSE::log::error("Skyrim 1.6.1170 or newer is needed.");
		return false;
	}
	return SKSE::GetMessagingInterface()->RegisterListener(on_message);
}
