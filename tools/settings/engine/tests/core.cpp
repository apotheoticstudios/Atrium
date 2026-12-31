// Tests of core.h, without the game. The tests of `atrium-settings` use the same two files.
// SPDX-License-Identifier: GPL-3.0-only
// The extra permissions in EXCEPTIONS.md count too, see README.md.
#include "../src/session.h"

#include <cstdio>
#include <fstream>
#include <limits>
#include <sstream>

using namespace atrium;

#define CHECK(what)                                                  \
	if (!(what)) {                                                   \
		std::printf("%s:%d is wrong: %s\n", __FILE__, __LINE__, #what); \
		std::exit(1);                                                \
	}

static std::string load(const std::string& a_file)
{
	std::ifstream      file{ a_file, std::ios::binary };
	std::ostringstream text;
	text << file.rdbuf();
	auto all = text.str();
	std::erase(all, '\r');
	CHECK(!all.empty());
	return all;
}

template <class F>
static std::string refusal(F a_do)
{
	try {
		a_do();
	} catch (const std::runtime_error& e) {
		return e.what();
	}
	return {};
}

static void reads_and_writes_both_files(const std::string& a_menus, const std::string& a_wishes)
{
	const auto seen = Lines::read_menus(a_menus);
	const auto& menus = seen.menus;
	CHECK(seen.others == std::vector<std::string>{ "MCM Memory" } && menus[0].stamp == "1a-2b" && menus[1].stamp.empty());
	CHECK(menus.size() == 2 && menus[0].script == "LampMenu" && menus[1].title == "Quiet Rain");
	const auto& lamp = menus[0].options;
	CHECK(lamp.size() == 9 && lamp[0].help == "First line\nSecond line" && lamp[1].kind == Kind::shown);
	CHECK((lamp[2].place == Place{ "Look", "Light", "Size" }) && lamp[2].max == "2.5" && lamp[2].preset == "1");
	CHECK(lamp[4].entries.size() == 3 && lamp[4].entries[2] == "Long \\ thin");
	CHECK(lamp[5].value == "Old\tLamp" && lamp[7].place.group.empty() && lamp[7].place.page == "Look");
	CHECK(menus[0].failed.size() == 1 && menus[0].failed[0].why == Verdict::gone);
	CHECK(menus[1].options[0].entries.empty() && menus[1].options[0].place.page == "$Rain");
	CHECK(Lines::write(seen) == a_menus);

	const auto wishes = Lines::read_wishes(a_wishes);
	CHECK(wishes.off.size() == 2 && !wishes.off[0].place && (wishes.off[1].place == Place{ "Look", "Light", "Glow" }) && wishes.all.size() == 4 && wishes.all[1].value == "Long \\ thin" && wishes.all[1].was == "Round");
	CHECK(Lines::write(wishes) == a_wishes);
	CHECK(Lines::read_wishes("").all.empty());
	const auto windows = Lines::read_wishes("Atrium wishes 1\r\noff\tLamp\r\n\r\n");
	CHECK(windows.off.size() == 1 && windows.off[0].script == "Lamp" && !windows.off[0].place);

	// One odd line, and nothing of the file counts.
	for (const std::string odd : { "set\tA\tB", "sett\tA", "set\tM\t\t\tO\tbutton\t1\t0", "off\tA\\x", "off\tA\\", "off\tA\tB", "take\t1" }) {
		CHECK(refusal([&] { Lines::read_wishes(a_wishes + odd); }).starts_with("line 8: "));
	}
	for (const std::string odd : { "toggle\tA\t1", "slider\tA\t1\t\t\t0\t1", "list\tA\t1\t", "failed\t\t\tA\tset it", "menu\tA", "other", "menu\tA\tB\tC" }) {
		CHECK(!refusal([&] { Lines::read_menus(a_menus + odd); }).empty());
	}
	CHECK(refusal([&] { Lines::read_menus("Atrium menus 1\npage\tA"); }) == "line 2: unknown text");
	CHECK(refusal([&] { Lines::read_menus("Atrium menus 2\n"); }) == "line 1: unknown text");
	CHECK(refusal([&] { Lines::read_wishes(a_menus); }) == "line 1: unknown text");
}

static void sets_only_what_the_menu_allows(const std::string& a_menus, const std::string& a_wishes)
{
	auto       menus = Lines::read_menus(a_menus).menus;
	const auto wishes = Lines::read_wishes(a_wishes);
	for (const auto& wish : wishes.all) {
		CHECK(judge(menus[wish.script == "RainMenu"], wish) == Verdict::set && !is_off(wishes, wish));
	}
	CHECK((is_off(wishes, "SNOWMENU", { "", "", "Any" }) && is_off(wishes, "lampmenu", { "Look", "Light", "Glow" })));

	const auto check = [&](const Place& a_place, Kind a_kind, const std::string& a_value, Verdict a_verdict) {
		if (judge(menus[0], { "lampmenu", a_place, a_kind, a_value, "" }) != a_verdict) {
			std::printf("%s = %s\n", a_place.name.c_str(), a_value.c_str());
			CHECK(false);
		}
	};
	const Place burns{ "", "", "Lamp burns" }, size{ "Look", "Light", "Size" }, glow{ "Look", "Light", "Glow" };
	const Place shape{ "Look", "Light", "Shape" }, name{ "Look", "Name", "Name" }, key{ "Look", "Name", "Size" };
	check(burns, Kind::toggle, "1", Verdict::same);
	check(burns, Kind::toggle, "2", Verdict::limits);
	check(burns, Kind::toggle, "", Verdict::limits);
	check(burns, Kind::slider, "0", Verdict::kind);
	check({ "Look", "", "Lamp burns" }, Kind::toggle, "0", Verdict::gone);
	check(size, Kind::slider, "1.500001", Verdict::same);
	check(size, Kind::slider, "2.5", Verdict::set);
	check(size, Kind::slider, "2.6", Verdict::limits);
	check(size, Kind::slider, "-0.1", Verdict::limits);
	check(size, Kind::slider, "nan", Verdict::limits);
	check(size, Kind::slider, "1 metre", Verdict::limits);
	check(glow, Kind::color, "16744449", Verdict::set);
	check(glow, Kind::color, "16777216", Verdict::limits);
	check(shape, Kind::list, "ROUND", Verdict::same);
	check(shape, Kind::list, "square", Verdict::set);
	// Never by its number.
	check(shape, Kind::list, "1", Verdict::entry);
	check(name, Kind::text, "Old\tlamp", Verdict::set);
	check(key, Kind::key, "281", Verdict::set);
	check(key, Kind::key, "282", Verdict::limits);
	check(key, Kind::key, "30.5", Verdict::limits);
	check({ "Look", "", "Twin" }, Kind::toggle, "1", Verdict::twice);
	// A button is never pressed, whatever the file says.
	check({ "", "", "Install" }, Kind::shown, "Installed", Verdict::kind);
	check({ "", "", "Install" }, Kind::toggle, "1", Verdict::kind);
	const Option button{ { "", "", "Install" }, Kind::shown, "Click", "", "", "", "", "", {}, false, -1 };
	CHECK(!fits(button, "Click"));

	menus[0].options[4].entries.push_back("SQUARE");
	check(shape, Kind::list, "Square", Verdict::entry);
	menus[0].options[2].locked = true;
	check(size, Kind::slider, "2", Verdict::locked);
	check(size, Kind::slider, "1.5", Verdict::same);
	menus[0].options[2].locked = false;
	menus[0].options[2].max = "inf";
	check(size, Kind::slider, "inf", Verdict::limits);
	menus[0].options[2].max.clear();
	check(size, Kind::slider, "2", Verdict::limits);
}

static void remembers_only_what_the_user_changed(const std::string& a_menus)
{
	const auto before = Lines::read_menus(a_menus).menus[0];
	auto       after = before;
	Wishes     wishes;
	remember(wishes, before, after, true);
	CHECK(wishes.all.empty());

	after.options[0].value = "0";
	after.options[1].value = "Installed";
	after.options[2].value = "1.5000001";
	after.options[7].value = "1";
	after.options.push_back({ { "Look", "", "New" }, Kind::toggle, "1", "", "", "", "", "", {}, false, -1 });
	remember(wishes, before, after, true);
	CHECK(wishes.all.size() == 1 && wishes.all[0].place.name == "Lamp burns" && wishes.all[0].value == "0" && wishes.all[0].was == "1");
	CHECK(judge(after, wishes.all[0]) == Verdict::same);

	// The last change counts, and the way back still goes to the start.
	auto last = after;
	last.options[0].value = "1";
	last.options[4].value = "Square";
	remember(wishes, after, last, true);
	CHECK(wishes.all.size() == 2 && wishes.all[0].value == "1" && wishes.all[0].was == "1" && wishes.all[1].was == "Round");

	// An update made another kind of option of it.
	auto update = last;
	update.options[4].kind = Kind::text;
	auto then = update;
	then.options[4].value = "Star";
	remember(wishes, update, then, true);
	CHECK(wishes.all.size() == 2 && wishes.all[1].kind == Kind::text && wishes.all[1].value == "Star" && wishes.all[1].was == "Square");

	// A button for the normal values changed one they had chosen before. Another one was never set in this save.
	auto normal = then;
	normal.options[0].value = "0";
	normal.options[4].value = "Moon";
	normal.failed.push_back({ normal.options[4].place, Verdict::refused });
	remember(wishes, {}, normal, true);
	CHECK(wishes.all.size() == 2 && wishes.all[0].value == "0" && wishes.all[0].was == "1" && wishes.all[1].value == "Star");
	normal.failed = { { {}, Verdict::silent } };
	normal.options[0].value = "1";
	remember(wishes, {}, normal, true);
	CHECK(wishes.all[0].value == "0" && wishes.all[1].value == "Star");

	// A new character who opens the menu before anything was set still has the normal values. Only what they touch counts.
	auto fresh = normal;
	fresh.failed.clear();
	Menu touched;
	touched.options.push_back(fresh.options[4]);
	fresh.options[4].value = "Sun";
	remember(wishes, touched, fresh, false);
	CHECK(wishes.all[0].value == "0" && wishes.all[1].value == "Sun");

	Wishes none{ { { "lampmenu", {} } }, {} };
	remember(none, before, last, true);
	CHECK(none.all.empty());
	Wishes one{ { { "LampMenu", Place{ "", "", "Lamp burns" } } }, {} };
	remember(one, before, after, true);
	CHECK(one.all.empty());

	// The first page was not chosen yet, so it had no name.
	Menu early, late;
	late.script = "LampMenu";
	early.options.push_back(before.options[2]);
	early.options[0].place.page.clear();
	late.options.push_back(before.options[2]);
	late.options[0].value = "2";
	remember(one, early, late, true);
	CHECK(one.all.size() == 1 && one.all[0].place.page == "Look" && one.all[0].was == "1.5");
}

static void reads_a_page_as_the_script_has_it()
{
	enum { empty, header, text, toggle, slider, menu, color, key, input };
	constexpr int locked = 0x100, hidden = 0x200, unmap = 0x400;
	Raw raw;
	const auto add = [&](int a_type, const char* a_text, const char* a_string, float a_number) {
		raw.flags.push_back(a_type);
		raw.texts.push_back(a_text);
		raw.strings.push_back(a_string);
		raw.numbers.push_back(a_number);
	};
	// Two columns, one after the other.
	add(toggle, "Early", "", 1);
	add(empty, "", "", 0);
	add(header, "Left", "", 0);
	add(header, "Right", "", 0);
	add(slider, "Size", "{1} m", 0.1f);
	add(menu, "Shape", "Round", 0);
	add(color | locked, "Glow", "", 16744448);
	add(key | unmap, "Key", "", -1);
	add(header, "Below", "", 0);
	add(input, "Name", "Old", 0);
	add(text, "Install", "Click", 0);
	add(toggle | hidden, "Secret", "", 1);
	add(toggle, "Uninstall this mod", "", 0);
	add(toggle, "Rain", "", 0);
	add(99, "Odd", "", 0);
	const auto all = read("Page", raw);
	const auto is = [&](std::size_t a_at, const char* a_group, const char* a_name, Kind a_kind, const char* a_value, int a_number) {
		const auto& one = all[a_at];
		return one.place == Place{ "Page", a_group, a_name } && one.kind == a_kind && one.value == a_value && one.at == a_number;
	};
	CHECK(all.size() == 9);
	CHECK(is(0, "", "Early", Kind::toggle, "1", 0));
	CHECK(is(1, "Left", "Size", Kind::slider, "0.1", 4));
	CHECK(is(2, "Right", "Shape", Kind::list, "Round", 5));
	CHECK(is(3, "Left", "Glow", Kind::color, "16744448", 6) && all[3].locked && !all[2].locked);
	CHECK(is(4, "Right", "Key", Kind::key, "-1", 7) && !all[4].locked);
	CHECK(is(5, "Right", "Name", Kind::text, "Old", 9));
	CHECK(is(6, "Below", "Install", Kind::shown, "Click", 10));
	CHECK(is(7, "Below", "Uninstall this mod", Kind::shown, "0", 12));
	CHECK(is(8, "Right", "Rain", Kind::toggle, "0", 13));

	// With one headline over both columns, it counts for both.
	raw = {};
	add(header, "All", "", 0);
	add(empty, "", "", 0);
	add(toggle, "Left one", "", 0);
	add(toggle, "Right one", "", 0);
	CHECK(read("", raw)[1].place.group == "All" && read("", raw)[0].place.group == "All");

	// No key and no colour is that large, and it would not fit into a whole number.
	raw = {};
	add(key, "Key", "", 1e30f);
	add(color, "Glow", "", -std::numeric_limits<float>::infinity());
	CHECK(read("", raw)[0].value == "0" && read("", raw)[1].value == "0");
	raw = {};
	add(toggle, "On", "", 0);

	// A closed menu has buffers with one place. A broken one can have less of one kind.
	raw.numbers.clear();
	CHECK(read("", raw).empty() && read("", {}).empty());
}

static void knows_buttons_and_other_tools()
{
	for (const auto name : { "Uninstall", "$MYMOD_UNINSTALL", "<font color='#FF0000'>Reset</font> all", "Clean-up", "Load Preset 3", "Shut down mod" }) {
		CHECK(is_button(name));
	}
	for (const auto name : { "", "Lamp burns", "Preset", "Autosave", "Installed lamps", "Loading screens", "Resettle people" }) {
		CHECK(!is_button(name));
	}
	CHECK(other("MCMMemory.dll") == "MCM Memory" && other("MCM Replacer.DLL") == "MCM Replacer" && other("McmRecorder.SE.esp") == "MCM Recorder");
	CHECK(other("Lodestar.dll") == "Lodestar" && other("AetheriumHub.dll") == "Aetherium" && other("MCM-Save-Restore.dll") == "MCM Save Restore");
	for (const auto name : { "MCMHelper.dll", "MCMMemory.ini", "AtriumSettings.dll", "SkyUI_SE.esp", "Patch for Lodestar.esp", "" }) {
		CHECK(other(name).empty());
	}
}

static void knows_what_was_read_before()
{
	CHECK(is_known("1a-2b/3", "1a-2b/3") && is_known("1a-2b/3", "1a-2b/0") && !is_known("1a-2b/3", "1a-2b/4") && is_known("1a-2b/10", "1a-2b/9"));
	CHECK(!is_known("1a-2b/3", "1a-2c/3") && !is_known("", "1a-2b/3") && !is_known("", "/0") && is_known("/2", "/2"));
}

static void numbers_stay_the_same()
{
	for (const float value : { 0.1f, 2.5f, 100.0f, -1.0f, 0.0f, 1.0f / 3.0f, 1e-7f, 123456789.0f }) {
		CHECK(static_cast<float>(*number(text(value))) == value);
	}
	CHECK(text(0.1f) == "0.1" && text(100.0f) == "100" && text(2.5f) == "2.5");
}

static void takes_over_a_whole_save(const std::string& a_menus)
{
	const auto lamp = Lines::read_menus(a_menus).menus[0];
	Wishes     wishes{ { { "LampMenu", Place{ "Look", "Name", "Size" } } }, { { "lampmenu", { "Look", "Light", "Size" }, Kind::slider, "2", "1" } } };
	take(wishes, lamp);
	// Without the button, the twins, the key that is left out, and what was chosen before.
	CHECK(wishes.all.size() == 5 && wishes.all[0].value == "2");
	for (const auto name : { "Lamp burns", "Glow", "Shape", "Name" }) {
		const auto found = std::ranges::find_if(wishes.all, [&](const Wish& wish) { return wish.place.name == name; });
		CHECK(found != wishes.all.end() && found->value == found->was && judge(lamp, *found) == Verdict::same);
	}
	take(wishes, lamp);
	CHECK(wishes.all.size() == 5);
	// The menu does not let anybody change it, so nobody chose it.
	auto closed = lamp;
	closed.script = "OtherMenu";
	for (auto& option : closed.options) {
		option.locked = true;
	}
	take(wishes, closed);
	CHECK(wishes.all.size() == 5);
	wishes.take = true;
	CHECK(Lines::read_wishes(Lines::write(wishes)).take && Lines::write(wishes).starts_with("Atrium wishes 1\ntake\noff"));
	CHECK(!Lines::read_wishes("Atrium wishes 1\n").take);

	// Everything is off, and what the user wanted is still there.
	wishes = Lines::read_wishes("Atrium wishes 1\noff\nset\tLampMenu\t\t\tLamp burns\ttoggle\t0\t1\n");
	CHECK(is_off(wishes, wishes.all[0]) && is_off(wishes, "RainMenu", {}) && Lines::write(wishes).starts_with("Atrium wishes 1\noff\nset\t"));
	take(wishes, lamp);
	CHECK(wishes.all.size() == 1);
}

static void makes_utf8_of_old_texts()
{
	CHECK(utf8("Plain") == "Plain" && utf8("Gr\xC3\xB6\xC3\x9F" "e \xE2\x82\xAC") == "Gr\xC3\xB6\xC3\x9F" "e \xE2\x82\xAC");
	CHECK(utf8("Gr\xF6\xDF" "e") == "Gr\xC3\xB6\xC3\x9F" "e" && utf8("\x80\x93") == "\xE2\x82\xAC\xE2\x80\x9C");
	CHECK(utf8("\xC3") == "\xC3\x83" && utf8("\xFF") == "\xC3\xBF" && utf8("").empty());
	const std::string odd(9, '\x81');
	CHECK(utf8('\xFF' + odd).starts_with("\xC3\xBF"));
}

// A menu of a mod that does not exist, with all that can go wrong.
class Mod : public Script
{
public:
	bool        on = false, asks = false, uninstall = false, stubborn = false, secret = false;
	int         preset = 0, glow = 255, hotkey = 38;
	float       size = 1;
	std::string name = "Old", at;
	// What happened.
	int         opened = 0, closed = 0, pressed_texts = 0, presses = 0, reads = 0, questions = 0;
	bool        yes = false, agreed = false, no_list = false, silent = false, journal = false;
	std::string stop_at;

	void agree(bool a_yes) override { yes = a_yes; }
	void open() override
	{
		CHECK(opened == closed);
		++opened;
		at.clear();
	}
	void close() override
	{
		++closed;
		if (silent) {
			throw Silent{};
		}
		if (journal) {
			throw Stopped{};
		}
	}
	std::vector<std::string> pages() override
	{
		return on ? std::vector<std::string>{ "Main", "", "More" } : std::vector<std::string>{ "Main" };
	}
	void page(const std::string& a_name, int a_number) override
	{
		CHECK(opened == closed + 1);
		CHECK(a_number == (a_name.empty() ? -1 : a_name == "Main" ? 0 : 2));
		if (a_name == stop_at && !stop_at.empty()) {
			throw Stopped{};
		}
		if (silent) {
			throw Silent{};
		}
		at = a_name;
		++reads;
		agreed |= yes;
	}
	Raw raw() override
	{
		Raw        raw;
		const auto add = [&](int a_type, const char* a_text, const std::string& a_string, float a_number) {
			raw.flags.push_back(a_type);
			raw.texts.push_back(a_text);
			raw.strings.push_back(a_string);
			raw.numbers.push_back(a_number);
		};
		if (at == "More") {
			add(4, "Size", "{0}", size);
			add(5, "Preset", preset ? "Hard" : "Soft", 0);
			add(6, "Glow", "", static_cast<float>(glow));
			add(7, "Hotkey", "", static_cast<float>(hotkey));
			add(8, "Name", name, 0);
			add(4 | 0x100, "Locked", "{0}", 3);
		} else {
			add(3, "Enabled", "", on);
			add(2, "Give gold", "Click", 0);
			add(3, "Uninstall", "", uninstall);
			add(3, "Asks", "", asks);
			add(3, "Stubborn", "", stubborn);
			add(3 | 0x200, "Secret", "", secret);
		}
		return raw;
	}
	Slider slider(int a_at) override
	{
		CHECK(at == "More" && a_at == 0);
		return { 1, 0, 10, 0.5f };
	}
	List list(int a_at) override
	{
		CHECK(at == "More" && a_at == 1);
		return no_list ? List{ -1, {} } : List{ 0, { "Soft", "Hard" } };
	}
	int  color(int) override { return -1; }
	void input(int) override {}
	void accept_slider(float a_value) override { size = a_value; }
	void accept_list(int a_entry) override
	{
		preset = a_entry;
		size = a_entry ? 9.0f : 1.0f;
	}
	void accept_color(int a_value) override { glow = a_value; }
	void accept_input(const std::string& a_text) override { name = a_text; }
	void press(int a_at) override
	{
		++presses;
		if (at == "More") {
			CHECK(false);
		}
		switch (a_at) {
		case 0:
			on = !on;
			break;
		case 1:
			++pressed_texts;
			break;
		case 2:
			uninstall = !uninstall;
			break;
		case 3:
			++questions;
			asks = yes ? !asks : asks;
			break;
		default:
			break;
		}
	}
	void key(int, int a_key) override { hotkey = a_key; }
};

// Two switches of which only one can be on, and two lists that have another order each time.
class Rivals : public Mod
{
public:
	bool        day = false, night = false, turned = false;
	int         lists = 0, first = 0;
	std::string chosen = "Soft";

	std::vector<std::string> pages() override { return {}; }
	Raw                      raw() override
	{
		return { { 3, 3, 5, 5 }, { "Day", "Night", "Preset", "Other" }, { "", "", chosen, "Soft" },
			{ static_cast<float>(day), static_cast<float>(night), 0, 0 } };
	}
	void press(int a_at) override
	{
		++presses;
		CHECK(presses < 20);
		auto& one = a_at == 0 ? day : night;
		one = !one;
		(a_at == 0 ? night : day) &= !one;
	}
	List list(int) override
	{
		++lists;
		turned = !turned;
		return no_list ? List{ first, {} } : List{ first, turned ? std::vector<std::string>{ "Soft", "Hard" } : std::vector<std::string>{ "Hard", "Soft" } };
	}
	void accept_list(int a_entry) override { chosen = (a_entry == 0) == turned ? "Soft" : "Hard"; }
};

static Wish wish(const char* a_page, const char* a_name, Kind a_kind, const char* a_value)
{
	return { "ModMenu", { a_page, "", a_name }, a_kind, a_value, "" };
}

static void reads_a_whole_menu_and_changes_nothing()
{
	Mod        mod;
	const auto small = Session{ mod }.read_all();
	// The page that is there first is the same as the first one, so it is not twice in the list.
	CHECK(small.size() == 5 && small[0].place.page == "Main" && mod.opened == 1 && mod.closed == 1 && mod.presses == 0);
	mod.on = true;
	const auto all = Session{ mod }.read_all();
	CHECK(all.size() == 11 && all[5].max == "10" && all[5].step == "0.5" && all[6].entries.size() == 2 && all[6].preset == "Soft");
	CHECK(all[7].preset.empty() && all[10].locked && all[10].max.empty());
	// Whatever a menu asks while it is read, the answer is No.
	CHECK(mod.presses == 0 && mod.size == 1 && !mod.yes && !mod.agreed);

	// It did something else than show a list.
	mod.no_list = true;
	CHECK(Session{ mod }.read_all()[6].entries.empty());

	// Whatever happens, the menu is closed again.
	const auto stopped = [&](auto a_what) {
		try {
			Session{ mod }.read_all();
		} catch (decltype(a_what)) {
			return mod.opened == mod.closed;
		}
		return false;
	};
	mod.stop_at = "More";
	CHECK(stopped(Stopped{}));
	mod.journal = true;
	CHECK(stopped(Stopped{}));
	mod.silent = true;
	CHECK(stopped(Silent{}));

	Rivals odd;
	odd.first = 7;
	CHECK(Session{ odd }.read_all()[2].preset.empty() && odd.lists == 2);
	// After one that is no list, the others are left alone.
	odd.no_list = true;
	CHECK(Session{ odd }.read_all()[3].entries.empty() && odd.lists == 3);
}

static void sets_a_whole_menu_once()
{
	Mod          mod;
	const Wishes wishes{ { { "ModMenu", Place{ "More", "", "Hotkey" } }, { "OtherMenu", {} } },
		{ wish("More", "Name", Kind::text, "New"), wish("More", "Size", Kind::slider, "4.5"), wish("More", "Preset", Kind::list, "hard"),
			wish("More", "Glow", Kind::color, "16711680"), wish("More", "Hotkey", Kind::key, "20"), wish("Main", "Asks", Kind::toggle, "1"),
			wish("Main", "Enabled", Kind::toggle, "1") } };
	auto         result = Session{ mod }.set("MODMENU", wishes);
	// The page that one of them shows is there too, and the list of presets does not win over the own size.
	CHECK(result.set == 6 && result.failed.empty());
	CHECK(mod.on && mod.asks && mod.questions == 1 && mod.size == 4.5f && mod.preset == 1 && mod.glow == 0xFF0000 && mod.name == "New");
	CHECK(mod.hotkey == 38 && mod.pressed_texts == 0 && mod.opened == mod.closed && !mod.yes);

	// The next time there is nothing to do.
	const auto presses = mod.presses, reads = mod.reads;
	result = Session{ mod }.set("ModMenu", wishes);
	CHECK(result.set == 0 && result.failed.empty() && mod.presses == presses && mod.questions == 1 && mod.reads == reads + 2);
	const auto opened = mod.opened;
	CHECK(Session{ mod }.set("OtherMenu", wishes).failed.empty() && mod.opened == opened);
}

static void says_what_could_not_be_set()
{
	Mod          mod;
	mod.on = true;
	const Wishes wishes{ {},
		{ wish("Main", "Stubborn", Kind::toggle, "1"), wish("Main", "Uninstall", Kind::toggle, "1"), wish("Main", "Give gold", Kind::shown, "Click"),
			wish("Main", "Secret", Kind::toggle, "1"), wish("More", "Size", Kind::slider, "11"), wish("More", "Preset", Kind::list, "1"),
			wish("More", "Locked", Kind::slider, "4"), wish("Gone", "Size", Kind::slider, "4") } };
	const auto   result = Session{ mod }.set("ModMenu", wishes);
	CHECK(result.set == 0 && result.failed.size() == wishes.all.size());
	const std::array expected{ Verdict::refused, Verdict::kind, Verdict::kind, Verdict::gone, Verdict::limits, Verdict::entry, Verdict::locked,
		Verdict::gone };
	for (std::size_t i = 0; i < expected.size(); ++i) {
		CHECK(result.failed[i].place == wishes.all[i].place && result.failed[i].why == expected[i]);
	}
	// Pressed once and not again, and never a button or a text.
	CHECK(mod.presses == 1 && mod.pressed_texts == 0 && !mod.uninstall && mod.size == 1 && mod.preset == 0);
}

static void never_goes_in_a_circle()
{
	Rivals     mod;
	const auto result = Session{ mod }.set("ModMenu",
		{ {}, { wish("", "Day", Kind::toggle, "1"), wish("", "Night", Kind::toggle, "1"), wish("", "Preset", Kind::list, "Hard") } });
	// One of them loses, and it says so.
	CHECK(result.set == 2 && result.failed.size() == 1 && result.failed[0].why == Verdict::refused && mod.day != mod.night && mod.presses <= 4);
	CHECK(mod.chosen == "Hard");
}

// Texts that show their next value with each press, and one that is a button.
class Turns : public Mod
{
public:
	std::vector<std::string> all{ "Off", "Some", "All" };
	std::size_t              now = 0;
	std::string              title = "Lamps";

	std::vector<std::string> pages() override { return {}; }
	Raw                      raw() override { return { { 2, 2 }, { title, "Reset" }, { all[now], "Click" }, { 0, 0 } }; }
	void                     press(int a_at) override
	{
		CHECK(a_at == 0);
		++presses;
		now = (now + 1) % all.size();
	}
};

static void presses_a_text_until_it_is_right()
{
	Turns        mod;
	const Wishes wishes{ {}, { wish("", "Lamps", Kind::turn, "all"), wish("", "Reset", Kind::turn, "Clicked") } };
	auto         result = Session{ mod }.set("ModMenu", wishes);
	CHECK(mod.presses == 2 && mod.now == 2 && result.set == 1 && result.failed.size() == 1 && result.failed[0].why == Verdict::kind);
	CHECK(Session{ mod }.set("ModMenu", wishes).set == 0 && mod.presses == 2);
	// The game can give a name back in other letters.
	mod.title = "LAMPS";
	mod.now = 0;
	CHECK(Session{ mod }.set("ModMenu", wishes).set == 1 && mod.now == 2);
	// Once around, and then it is as before.
	mod.presses = 0;
	result = Session{ mod }.set("ModMenu", { {}, { wish("", "Lamps", Kind::turn, "Many") } });
	CHECK(mod.presses == 3 && mod.now == 2 && result.failed.size() == 1 && result.failed[0].why == Verdict::entry);
	// It does nothing.
	mod.all = { "Off" };
	mod.now = 0;
	mod.presses = 0;
	result = Session{ mod }.set("ModMenu", wishes);
	CHECK(mod.presses == 1 && result.failed[0].why == Verdict::entry);

	// What the user pressed in the game counts for the next save too, but only of a text that is known as a choice.
	const Place  lamps{ "", "", "Lamps" }, other{ "", "", "Other" };
	const auto   shown = [](const Place& a_place, const char* a_value) { return Option{ a_place, Kind::shown, a_value, "", "", "", "", "", {}, false, 0 }; };
	Wishes       own{ {}, { wish("", "Lamps", Kind::turn, "All") } };
	const Menu   before{ "ModMenu", "", "", "", { shown(lamps, "All"), shown(other, "A") }, {} };
	const Menu   after{ "ModMenu", "", "", "", { shown(lamps, "Some"), shown(other, "B") }, {} };
	remember(own, before, after, true);
	CHECK(own.all.size() == 1 && own.all[0].value == "Some");
}

static void leaves_out_a_menu_at_which_the_game_ended_twice()
{
	const std::string lamps{ "LampMenu" };
	auto              last = attempt({}, lamps);
	CHECK(last.times == 1 && !is_bad({}, lamps) && !is_bad(last, lamps));
	// Another menu had its turn at the end, so it was not this one.
	CHECK(attempt(last, "RainMenu").times == 1);
	last = attempt(last, "lampmenu");
	CHECK(last.times == 2 && is_bad(last, lamps) && !is_bad(last, "RainMenu"));

	Wishes wishes{ {}, { wish("", "Lamps", Kind::toggle, "1") } };
	Menu   menu{ lamps, "", "", "", {}, {} };
	CHECK(!is_left_out(wishes, menu));
	leave_out(wishes, menu);
	leave_out(wishes, menu);
	CHECK(is_left_out(wishes, menu) && wishes.off.size() == 1 && wishes.all.size() == 1);
	// Both files know it, and the user can turn it on again.
	const auto text = Lines::write(Seen{ {}, { menu } });
	CHECK(text.ends_with("failed\t\t\t\tcrashed\n") && Lines::read_menus(text).menus[0].failed[0].why == Verdict::crashed);
	CHECK(is_left_out(Lines::read_wishes(Lines::write(wishes)), menu));
	wishes.off.clear();
	CHECK(!is_left_out(wishes, menu));
}

int main(int, char** a_args)
{
	const std::string folder{ a_args[1] };
	const auto        menus = load(folder + "/menus.txt"), wishes = load(folder + "/wishes.txt");
	reads_and_writes_both_files(menus, wishes);
	sets_only_what_the_menu_allows(menus, wishes);
	remembers_only_what_the_user_changed(menus);
	reads_a_page_as_the_script_has_it();
	knows_buttons_and_other_tools();
	knows_what_was_read_before();
	numbers_stay_the_same();
	takes_over_a_whole_save(menus);
	makes_utf8_of_old_texts();
	reads_a_whole_menu_and_changes_nothing();
	sets_a_whole_menu_once();
	says_what_could_not_be_set();
	never_goes_in_a_circle();
	presses_a_text_until_it_is_right();
	leaves_out_a_menu_at_which_the_game_ended_twice();
	std::puts("All tests passed.");
}
