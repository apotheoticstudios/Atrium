// How a menu is read and set, step by step. It knows the menu only as a `Script`, so it can be tested without the game.
// SPDX-License-Identifier: GPL-3.0-only
// The extra permissions in EXCEPTIONS.md count too, see README.md.
#pragma once

#include "core.h"

#include <iterator>

namespace atrium
{
	// The script did not answer in time.
	struct Silent
	{};

	// The user opened the journal, or another save is being loaded.
	struct Stopped
	{};

	// One menu of SkyUI. Each function waits until the script is done, and can throw `Silent` or `Stopped`.
	class Script
	{
	public:
		struct Slider
		{
			float preset, min, max, step;
		};
		struct List
		{
			int                      preset;
			std::vector<std::string> entries;
		};

		virtual ~Script() = default;

		// What to say when the menu asks something. Without this, it is No.
		virtual void agree(bool a_yes) = 0;
		virtual void open() = 0;
		// Also when the user has just opened the journal, because an open menu must be closed again.
		virtual void                     close() = 0;
		virtual std::vector<std::string> pages() = 0;
		virtual void                     page(const std::string& a_name, int a_number) = 0;
		virtual Raw                      raw() = 0;
		// These three open the small window for an option, and the four after them say what was chosen in it.
		virtual Slider slider(int a_at) = 0;
		virtual List   list(int a_at) = 0;
		virtual int    color(int a_at) = 0;
		virtual void   input(int a_at) = 0;
		virtual void   accept_slider(float a_value) = 0;
		virtual void   accept_list(int a_entry) = 0;
		virtual void   accept_color(int a_value) = 0;
		virtual void   accept_input(const std::string& a_text) = 0;
		virtual void   press(int a_at) = 0;
		virtual void   key(int a_at, int a_key) = 0;
	};

	class Session
	{
	public:
		explicit Session(Script& a_script) :
			script(a_script)
		{}

		// All pages, with limits and entries. Nothing is changed.
		std::vector<Option> read_all()
		{
			std::vector<Option> all, first;
			opened(false, [&] {
				for (const auto& [name, number] : pages()) {
					auto options = page(name, number);
					if (number < 0) {
						first = std::move(options);
						continue;
					}
					// Many menus show their first page before one is chosen.
					if (!first.empty() && same_names(first, options)) {
						first.clear();
					}
					for (auto& option : options) {
						ask(option);
					}
					all.insert(all.end(), std::make_move_iterator(options.begin()), std::make_move_iterator(options.end()));
				}
				if (!first.empty()) {
					script.page("", -1);
					for (auto& option : first) {
						ask(option);
					}
					all.insert(all.begin(), std::make_move_iterator(first.begin()), std::make_move_iterator(first.end()));
				}
			});
			return all;
		}

		struct Result
		{
			// How many have another value now.
			std::size_t         set = 0;
			std::vector<Failed> failed;
		};

		// What could not be set, and why, is in the result.
		Result set(const std::string& a_name, const Wishes& a_wishes)
		{
			std::vector<Own> own;
			for (const auto& wish : a_wishes.all) {
				if (lower(wish.script) == lower(a_name) && !is_off(a_wishes, wish)) {
					own.push_back({ &wish });
				}
			}
			Result result;
			if (own.empty()) {
				return result;
			}
			opened(true, [&] {
				// One setting can show more pages, so once more if anything was set.
				for (bool again = true; again;) {
					again = false;
					for (const auto& [name, number] : pages()) {
						const auto here = [&](const Own& each) { return lower(each.wish->place.page) == lower(name); };
						if (std::ranges::none_of(own, here)) {
							continue;
						}
						while (const auto found = next(own, name, number)) {
							put(found->option, found->own->wish->value);
							found->own->tried += 1;
							again = true;
						}
					}
				}
			});
			for (const auto& each : own) {
				if (each.verdict != Verdict::same) {
					result.failed.push_back({ each.wish->place, each.verdict });
				} else if (each.tried) {
					++result.set;
				}
			}
			return result;
		}

	private:
		Script& script;
		bool    lists = true;

		// A wish for this menu.
		struct Own
		{
			const Wish* wish;
			Verdict     verdict = Verdict::gone;
			int         tried = 0;
			// The menu had the value after it was set.
			bool worked = false;
			// What a text has shown before each press.
			std::vector<std::string> shown{};
		};
		struct Next
		{
			Own*   own;
			Option option;
		};

		// The first one on the page that can be set now. If there is none, all of them have their verdict.
		std::optional<Next> next(std::vector<Own>& a_own, const std::string& a_page, int a_number)
		{
			Menu now;
			now.options = page(a_page, a_number);
			for (auto& each : a_own) {
				if (lower(each.wish->place.page) == lower(a_page)) {
					each.verdict = Verdict::gone;
				}
			}
			for (auto& option : now.options) {
				for (auto& each : a_own) {
					const auto& wish = *each.wish;
					if (wish.place != option.place) {
						continue;
					}
					// It takes a while, so only if it matters.
					if (wish.kind == option.kind && !same(wish.kind, option.value, wish.value)) {
						ask(option);
					}
					each.verdict = judge(now, wish);
					each.worked |= each.verdict == Verdict::same;
					if (each.verdict != Verdict::set) {
						continue;
					}
					// The next press shows the next value. If one comes back, it has no such value any more.
					if (wish.kind == Kind::turn) {
						if (each.shown.size() < 24 && std::ranges::find(each.shown, option.value) == each.shown.end()) {
							each.shown.push_back(option.value);
							return Next{ &each, option };
						}
						each.verdict = Verdict::entry;
						continue;
					}
					// Another setting can change it again, such as a list of presets. A press that did
					// nothing is never repeated, because the second one could take it back.
					if (each.tried == 0 || (each.tried == 1 && each.worked)) {
						each.worked = false;
						return Next{ &each, option };
					}
					each.verdict = Verdict::refused;
				}
			}
			return std::nullopt;
		}

		template <class F>
		void opened(bool a_yes, F a_do)
		{
			struct Close
			{
				Script& script;
				~Close()
				{
					script.agree(false);
					try {
						script.close();
					} catch (const Silent&) {
					} catch (const Stopped&) {
					}
				}
			};
			script.agree(a_yes);
			const Close close{ script };
			script.open();
			a_do();
		}

		// The page without a name is the one that is there after opening.
		std::vector<std::pair<std::string, int>> pages()
		{
			std::vector<std::pair<std::string, int>> all{ { "", -1 } };
			int                                      number = 0;
			for (const auto& name : script.pages()) {
				if (!name.empty()) {
					all.emplace_back(name, number);
				}
				++number;
			}
			return all;
		}

		std::vector<Option> page(const std::string& a_name, int a_number)
		{
			script.page(a_name, a_number);
			return read(a_name, script.raw());
		}

		// Limits, entries and what is normal.
		void ask(Option& a_option)
		{
			if (a_option.locked) {
				return;
			}
			if (a_option.kind == Kind::slider) {
				const auto [preset, min, max, step] = script.slider(a_option.at);
				a_option.preset = text(preset);
				a_option.min = text(min);
				a_option.max = text(max);
				a_option.step = text(step);
			} else if (a_option.kind == Kind::list && lists) {
				auto [preset, entries] = script.list(a_option.at);
				// It may have done something else than show a list. So the others in this menu are left alone.
				lists = !entries.empty();
				if (preset >= 0 && static_cast<std::size_t>(preset) < entries.size()) {
					a_option.preset = entries[static_cast<std::size_t>(preset)];
				}
				a_option.entries = std::move(entries);
			} else if (a_option.kind == Kind::color) {
				const auto preset = script.color(a_option.at);
				a_option.preset = preset >= 0 ? std::to_string(preset) : "";
			}
		}

		void put(const Option& a_option, const std::string& a_value)
		{
			const auto value = number(a_value).value_or(0);
			switch (a_option.kind) {
			case Kind::toggle:
				script.press(a_option.at);
				break;
			case Kind::slider:
				script.slider(a_option.at);
				script.accept_slider(static_cast<float>(value));
				break;
			case Kind::list:
				// The answer can be another one now, so the entry is looked up in this one.
				{
					auto now = a_option;
					now.entries = script.list(a_option.at).entries;
					if (const auto at = entry(now, a_value)) {
						script.accept_list(static_cast<int>(*at));
					}
				}
				break;
			case Kind::color:
				script.color(a_option.at);
				script.accept_color(static_cast<int>(value));
				break;
			case Kind::key:
				script.key(a_option.at, static_cast<int>(value));
				break;
			case Kind::text:
				script.input(a_option.at);
				script.accept_input(a_value);
				break;
			case Kind::shown:
				// Only for a wish that is a `turn`, see `next`.
				script.press(a_option.at);
				break;
			case Kind::turn:
				break;
			}
		}
	};
}
