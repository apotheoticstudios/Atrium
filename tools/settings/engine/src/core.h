// The part of the engine that knows nothing about the game: reads and writes the two lists that it
// shares with `atrium-settings`, and says what may be set. See `settings/src/saves.rs`.
// SPDX-License-Identifier: GPL-3.0-only
// The extra permissions in EXCEPTIONS.md count too, see README.md.
#pragma once

#include <algorithm>
#include <array>
#include <charconv>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <vector>

namespace atrium
{
	enum class Kind
	{
		toggle,
		slider,
		list,
		color,
		key,
		text,
		// It shows something, or it is a button. The menu does not say which, so it is never pressed without a `turn`.
		shown,
		// Only in a wish: such a text that shows its next value with each press. `atrium-settings` has read that in the
		// script of the mod.
		turn
	};
	inline constexpr std::array<std::string_view, 8> kinds{ "toggle", "slider", "list", "color", "key", "text", "shown", "turn" };

	inline std::string lower(std::string a_text)
	{
		for (auto& c : a_text) {
			c = c >= 'A' && c <= 'Z' ? static_cast<char>(c + 32) : c;
		}
		return a_text;
	}

	// Where an option is. Never its number, which changes with the mod.
	struct Place
	{
		std::string page, group, name;

		// The game has one text for all that only differ in capital letters, so it can give back another one than the
		// mod wrote.
		bool operator==(const Place& a_other) const
		{
			return lower(page) == lower(a_other.page) && lower(group) == lower(a_other.group) && lower(name) == lower(a_other.name);
		}
	};

	struct Option
	{
		Place       place;
		Kind        kind;
		std::string value, help;
		// What the menu says is normal. Only sliders, lists and colours do.
		std::string preset;
		// Of a slider.
		std::string min, max, step;
		// Of a list.
		std::vector<std::string> entries;
		// The menu does not let anybody change it now. Not in the list, like the next one.
		bool locked = false;
		// Its number on the page, which only counts until the page is made again.
		int at = -1;
	};

	enum class Verdict
	{
		set,
		same,
		gone,
		kind,
		limits,
		entry,
		twice,
		locked,
		// The menu took it, and then had another value.
		refused,
		// The script of the menu did not answer. This one is for the whole menu, without a place.
		silent,
		// The game ended at this menu, more than once. It has no place either.
		crashed
	};
	inline constexpr std::array<std::string_view, 11> verdicts{ "set", "same", "gone", "kind", "limits", "entry", "twice", "locked", "refused",
		"silent", "crashed" };

	struct Failed
	{
		Place   place;
		Verdict why;
	};

	struct Menu
	{
		// The class of the script. It is the same in every save.
		std::string script, plugin, title;
		// What `is_known` compares.
		std::string stamp;

		std::vector<Option> options;
		// What was not set the last time.
		std::vector<Failed> failed;
	};

	// The first list.
	struct Seen
	{
		// Tools that restore settings too. With one of them, nothing is set.
		std::vector<std::string> others;
		std::vector<Menu>        menus;
	};

	struct Wish
	{
		std::string script;
		Place       place;
		Kind        kind;
		std::string value;
		// What it was before the first change, for a way back.
		std::string was;
	};

	struct Off
	{
		// Without it, all of them.
		std::string script;
		// Without it, the whole menu.
		std::optional<Place> place;

		bool operator==(const Off&) const = default;
	};

	struct Wishes
	{
		// What the user leaves as it is in each save.
		std::vector<Off>  off;
		std::vector<Wish> all;
		// The next save that is loaded is as the user wants all others.
		bool take = false;
	};

	inline std::string words(const std::string& a_text)
	{
		std::string words{ ' ' };
		for (const char c : lower(a_text)) {
			const bool letter = (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9') || static_cast<unsigned char>(c) >= 0x80;
			if (letter || words.back() != ' ') {
				words += letter ? c : ' ';
			}
		}
		return words.back() == ' ' ? words : words + ' ';
	}

	// Some mods have a switch that does something once, such as removing the mod. It must not happen
	// again in every save. Better one too many here than one too few.
	inline bool is_button(const std::string& a_name)
	{
		static constexpr std::array<std::string_view, 24> all{ "install", "uninstall", "reinstall", "reset", "restart", "refresh", "delete",
			"import", "export", "cleanup", "clean up", "load preset", "load profile", "load settings", "load defaults", "load config", "save preset",
			"save profile", "save settings", "save config", "restore defaults", "restore default", "shut down", "shutdown" };
		const auto name = words(a_name);
		return std::ranges::any_of(all, [&](const auto each) { return name.contains(" " + std::string(each) + " "); });
	}

	// The name of a tool that restores settings too, from the name of its file.
	inline std::string other(const std::string& a_file)
	{
		struct Tool
		{
			std::string_view part, name;
		};
		static constexpr std::array<Tool, 9> all{ { { "mcmmemory", "MCM Memory" }, { "mcmreplacer", "MCM Replacer" }, { "mcmrecorder", "MCM Recorder" },
			{ "mcmsaverestore", "MCM Save Restore" }, { "mcmbridge", "MCM Bridge" }, { "lodestar", "Lodestar" }, { "apocryphamenu", "Apocrypha" },
			{ "aetheriumhub", "Aetherium" }, { "aetherium", "Aetherium" } } };
		auto file = lower(a_file);
		if (!file.ends_with(".dll") && !file.ends_with(".esp")) {
			return {};
		}
		std::erase_if(file, [](char c) { return c == ' ' || c == '_' || c == '-'; });
		const auto found = std::ranges::find_if(all, [&](const auto& tool) { return file.starts_with(tool.part); });
		return found == all.end() ? std::string{} : std::string{ found->name };
	}

	// As short as it can be without becoming another number.
	inline std::string text(float a_value)
	{
		std::array<char, 64> text{};
		const auto end = std::to_chars(text.data(), text.data() + text.size(), a_value).ptr;
		return { text.data(), end };
	}

	inline std::optional<double> number(const std::string& a_text)
	{
		char*      end = nullptr;
		const auto value = std::strtod(a_text.c_str(), &end);
		const bool whole = !a_text.empty() && end == a_text.c_str() + a_text.size();
		return whole && std::isfinite(value) ? std::optional(value) : std::nullopt;
	}

	// The game has floats, so 0.1 is not always the same 0.1.
	inline double about(double a_value) { return 1e-5 * std::max(1.0, std::abs(a_value)); }

	inline bool same(Kind a_kind, const std::string& a_one, const std::string& a_other)
	{
		if (a_kind == Kind::text || a_kind == Kind::shown) {
			return a_one == a_other;
		}
		if (a_kind == Kind::list || a_kind == Kind::turn) {
			return lower(a_one) == lower(a_other);
		}
		const auto one = number(a_one), other = number(a_other);
		return one && other && std::abs(*one - *other) <= (a_kind == Kind::slider ? about(*one) : 0.0);
	}

	// The place of a text in a list. Nothing if it is not there, or more than once.
	inline std::optional<std::size_t> entry(const Option& a_option, const std::string& a_text)
	{
		std::optional<std::size_t> found;
		for (std::size_t i = 0; i < a_option.entries.size(); ++i) {
			if (same(Kind::list, a_option.entries[i], a_text)) {
				if (found) {
					return std::nullopt;
				}
				found = i;
			}
		}
		return found;
	}

	inline bool fits(const Option& a_option, const std::string& a_value)
	{
		const auto value = number(a_value);
		const auto whole = [&](double a_min, double a_max) {
			return value && *value >= a_min && *value <= a_max && *value == std::floor(*value);
		};
		switch (a_option.kind) {
		case Kind::toggle:
			return whole(0, 1);
		case Kind::color:
			return whole(0, 0xFFFFFF);
		case Kind::key:
			// The numbers of SKSE. -1 and 0 are no key.
			return whole(-1, 281);
		case Kind::slider:
			{
				const auto min = number(a_option.min), max = number(a_option.max);
				return value && min && max && *value >= *min - about(*min) && *value <= *max + about(*max);
			}
		case Kind::list:
			return entry(a_option, a_value).has_value();
		case Kind::text:
			return true;
		case Kind::shown:
		case Kind::turn:
			break;
		}
		return false;
	}

	// A page as the script of SkyUI has it, with one of each for every place on it.
	struct Raw
	{
		std::vector<int>         flags;
		std::vector<std::string> texts, strings;
		std::vector<float>       numbers;
	};

	inline std::vector<Option> read(const std::string& a_page, const Raw& a_raw)
	{
		enum
		{
			kEmpty,
			kHeader,
			kText,
			kToggle,
			kSlider,
			kMenu,
			kColor,
			kKey,
			kInput
		};
		std::vector<Option> all;
		const auto          size = std::min({ a_raw.flags.size(), a_raw.texts.size(), a_raw.strings.size(), a_raw.numbers.size() });
		const auto          type = [&](std::size_t i) { return a_raw.flags[i] & 0xFF; };
		// The one above in the same column, or else the last one before it.
		const auto headline = [&](std::size_t a_at) -> std::string {
			for (const std::size_t step : { 2, 1 }) {
				for (auto i = a_at; i >= step;) {
					i -= step;
					if (type(i) == kHeader) {
						return a_raw.texts[i];
					}
				}
			}
			return {};
		};
		for (std::size_t i = 0; i < size; ++i) {
			const int  flags = a_raw.flags[i] >> 8;
			const bool locked = flags & 1, hidden = flags & 2;
			if (type(i) <= kHeader || type(i) > kInput || hidden) {
				continue;
			}
			Option option{ { a_page, headline(i), a_raw.texts[i] }, Kind::shown, a_raw.strings[i], {}, {}, {}, {}, {}, {}, locked, static_cast<int>(i) };
			const auto number = a_raw.numbers[i];
			const auto whole = [&] { return std::to_string(static_cast<long long>(std::abs(number) < 1e9f ? number : 0.0f)); };
			switch (type(i)) {
			case kToggle:
				option.kind = is_button(option.place.name) ? Kind::shown : Kind::toggle;
				option.value = number != 0.0f ? "1" : "0";
				break;
			case kSlider:
				option.kind = Kind::slider;
				option.value = text(number);
				break;
			case kMenu:
				option.kind = Kind::list;
				break;
			case kColor:
				option.kind = Kind::color;
				option.value = whole();
				break;
			case kKey:
				option.kind = Kind::key;
				option.value = whole();
				break;
			case kInput:
				option.kind = Kind::text;
				break;
			default:
				break;
			}
			all.push_back(std::move(option));
		}
		return all;
	}

	inline bool is_off(const Wishes& a_wishes, const std::string& a_script, const Place& a_place)
	{
		return std::ranges::any_of(a_wishes.off, [&](const Off& off) {
			return off.script.empty() || (lower(off.script) == lower(a_script) && (!off.place || *off.place == a_place));
		});
	}

	inline bool is_off(const Wishes& a_wishes, const Wish& a_wish) { return is_off(a_wishes, a_wish.script, a_wish.place); }

	// The menu that is read or set now. It is only found at the next start if the game ended there.
	struct Attempt
	{
		std::string script;
		// In a row.
		int times = 0;
	};

	inline Attempt attempt(const Attempt& a_last, const std::string& a_script)
	{
		return { a_script, lower(a_last.script) == lower(a_script) ? a_last.times + 1 : 1 };
	}

	// Another mod can end the game at such a moment too, so once is not enough.
	inline bool is_bad(const Attempt& a_last, const std::string& a_script) { return attempt(a_last, a_script).times > 2; }

	// It stays as each save has it, until the user turns it on again.
	inline void leave_out(Wishes& a_wishes, Menu& a_menu)
	{
		if (!is_off(a_wishes, a_menu.script, {})) {
			a_wishes.off.push_back({ a_menu.script, {} });
		}
		a_menu.failed = { { {}, Verdict::crashed } };
	}

	inline bool is_left_out(const Wishes& a_wishes, const Menu& a_menu)
	{
		return is_off(a_wishes, a_menu.script, {}) && std::ranges::any_of(a_menu.failed, [](const Failed& failed) { return failed.why == Verdict::crashed; });
	}

	// The option at this place, and whether there is another one with the same names.
	inline std::pair<const Option*, bool> find(const Menu& a_menu, const Place& a_place)
	{
		const Option* found = nullptr;
		for (const auto& option : a_menu.options) {
			if (option.place == a_place) {
				if (found) {
					return { found, true };
				}
				found = &option;
			}
		}
		return { found, false };
	}

	// Whether the option is still of the kind that the wish is for.
	inline bool is_for(const Wish& a_wish, const Option& a_option)
	{
		const bool turns = a_wish.kind == Kind::turn && a_option.kind == Kind::shown && !is_button(a_option.place.name);
		return turns || (a_wish.kind == a_option.kind && a_wish.kind != Kind::shown);
	}

	// `set` if it may be set.
	inline Verdict judge(const Menu& a_menu, const Wish& a_wish)
	{
		const auto [option, twice] = find(a_menu, a_wish.place);
		if (!option) {
			return Verdict::gone;
		}
		if (twice) {
			return Verdict::twice;
		}
		if (!is_for(a_wish, *option)) {
			return Verdict::kind;
		}
		if (same(a_wish.kind, option->value, a_wish.value)) {
			return Verdict::same;
		}
		if (option->locked) {
			return Verdict::locked;
		}
		if (a_wish.kind != Kind::turn && !fits(*option, a_wish.value)) {
			return a_wish.kind == Kind::list ? Verdict::entry : Verdict::limits;
		}
		return Verdict::set;
	}

	// A stamp is `<files of the mod>/<number of pages>`. Another file means an update, and many mods have more pages
	// after they were started in a save. Another save with less of them says nothing new.
	inline bool is_known(const std::string& a_old, const std::string& a_new)
	{
		const auto old = a_old.rfind('/'), now = a_new.rfind('/');
		if (old == std::string::npos || now == std::string::npos || a_old.substr(0, old) != a_new.substr(0, now)) {
			return false;
		}
		return number(a_old.substr(old + 1)).value_or(-1) >= number(a_new.substr(now + 1)).value_or(0);
	}

	// Whether both have the same options, on whatever page.
	inline bool same_names(const std::vector<Option>& a_one, const std::vector<Option>& a_other)
	{
		return std::ranges::equal(a_one, a_other, [](const Option& a, const Option& b) {
			return a.kind == b.kind && a.place.group == b.place.group && a.place.name == b.place.name;
		});
	}

	// The user changed something in the menu itself. The last change counts, for every save. `a_before` has only what
	// they touched, as it was before. `a_set` says that the menu had all wishes when they opened it.
	inline void remember(Wishes& a_wishes, const Menu& a_before, const Menu& a_after, bool a_set)
	{
		// They may have pressed a button for the normal values, or chosen others from a list of presets. What could
		// not be set in this save says nothing about what they want.
		for (auto& wish : a_wishes.all) {
			const auto [option, twice] = find(a_after, wish.place);
			if (a_set && lower(wish.script) == lower(a_after.script) && !is_off(a_wishes, wish) && option && !twice && is_for(wish, *option) &&
				std::ranges::none_of(a_after.failed, [&](const Failed& failed) { return failed.place == wish.place || failed.why == Verdict::silent; })) {
				wish.value = option->value;
			}
		}
		for (const auto& before : a_before.options) {
			auto place = before.place;
			// Many menus show their first page before one is chosen, and it is in the list only once.
			if (place.page.empty() && !a_after.options.empty() && !find(a_after, place).first) {
				place.page = a_after.options[0].place.page;
			}
			const auto [option, twice] = find(a_after, place);
			if (!option || twice || find(a_before, before.place).second || is_off(a_wishes, a_after.script, place) ||
				before.kind != option->kind || option->kind == Kind::shown || same(option->kind, before.value, option->value)) {
				continue;
			}
			const auto old = std::ranges::find_if(a_wishes.all, [&](const Wish& wish) {
				return lower(wish.script) == lower(a_after.script) && wish.place == place;
			});
			if (old == a_wishes.all.end()) {
				a_wishes.all.push_back({ a_after.script, place, option->kind, option->value, before.value });
			} else {
				if (old->kind != option->kind) {
					old->was = before.value;
				}
				old->kind = option->kind;
				old->value = option->value;
			}
		}
	}

	// Everything in this menu is as the user wants it in all saves. What they chose before stays.
	inline void take(Wishes& a_wishes, const Menu& a_menu)
	{
		for (const auto& option : a_menu.options) {
			const bool chosen = std::ranges::any_of(a_wishes.all, [&](const Wish& wish) {
				return lower(wish.script) == lower(a_menu.script) && wish.place == option.place;
			});
			if (!chosen && !option.locked && fits(option, option.value) && !find(a_menu, option.place).second &&
				!is_off(a_wishes, a_menu.script, option.place)) {
				a_wishes.all.push_back({ a_menu.script, option.place, option.kind, option.value, option.value });
			}
		}
	}

	// Mods have texts in the old encoding of Windows too.
	inline std::string utf8(const std::string& a_text)
	{
		const auto is_utf8 = [&] {
			for (std::size_t i = 0; i < a_text.size();) {
				const auto        c = static_cast<unsigned char>(a_text[i]);
				const std::size_t more = c < 0x80 ? 0 : c >= 0xC2 && c < 0xE0 ? 1 : c >= 0xE0 && c < 0xF0 ? 2 : c >= 0xF0 && c < 0xF5 ? 3 : 9;
				if (more == 9 || i + more >= a_text.size()) {
					return false;
				}
				for (std::size_t n = 1; n <= more; ++n) {
					if ((static_cast<unsigned char>(a_text[i + n]) & 0xC0) != 0x80) {
						return false;
					}
				}
				i += more + 1;
			}
			return true;
		};
		if (is_utf8()) {
			return a_text;
		}
		// 0x80 to 0x9F of Windows-1252. All others are the same as in Unicode.
		static constexpr std::array<std::uint16_t, 32> special{
			0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F,
			0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178
		};
		std::string text;
		for (const char each : a_text) {
			std::uint32_t c = static_cast<unsigned char>(each);
			c = c >= 0x80 && c < 0xA0 ? special[c - 0x80] : c;
			if (c < 0x80) {
				text += each;
			} else if (c < 0x800) {
				text += static_cast<char>(0xC0 | c >> 6);
				text += static_cast<char>(0x80 | (c & 0x3F));
			} else {
				text += static_cast<char>(0xE0 | c >> 12);
				text += static_cast<char>(0x80 | (c >> 6 & 0x3F));
				text += static_cast<char>(0x80 | (c & 0x3F));
			}
		}
		return text;
	}

	// One line for each thing, with tabs between its parts.
	class Lines
	{
	public:
		static constexpr std::string_view menus{ "Atrium menus 1" }, wishes{ "Atrium wishes 1" };

		static std::string write(const Seen& a_seen)
		{
			std::string text{ menus };
			text += '\n';
			for (const auto& other : a_seen.others) {
				line(text, { "other", other });
			}
			for (const auto& menu : a_seen.menus) {
				line(text, { "menu", menu.script, menu.plugin, menu.title, menu.stamp });
				std::string page, group;
				for (const auto& option : menu.options) {
					if (option.place.page != page) {
						page = option.place.page;
						group.clear();
						line(text, { "page", page });
					}
					if (option.place.group != group) {
						group = option.place.group;
						line(text, { "group", group });
					}
					std::vector<std::string_view> parts{ name(option.kind), option.place.name, option.value, option.help };
					if (option.kind == Kind::slider) {
						parts.insert(parts.end(), { option.preset, option.min, option.max, option.step });
					} else if (option.kind == Kind::list) {
						parts.push_back(option.preset);
						parts.insert(parts.end(), option.entries.begin(), option.entries.end());
					} else if (option.kind == Kind::color) {
						parts.push_back(option.preset);
					}
					line(text, parts);
				}
				for (const auto& [place, why] : menu.failed) {
					line(text, { "failed", place.page, place.group, place.name, verdicts[static_cast<std::size_t>(why)] });
				}
			}
			return text;
		}

		static std::string write(const Wishes& a_wishes)
		{
			std::string text{ wishes };
			text += '\n';
			if (a_wishes.take) {
				line(text, { "take" });
			}
			for (const auto& off : a_wishes.off) {
				const auto place = off.place.value_or(Place{});
				line(text, off.place          ? std::vector<std::string_view>{ "off", off.script, place.page, place.group, place.name } :
						   off.script.empty() ? std::vector<std::string_view>{ "off" } :
												std::vector<std::string_view>{ "off", off.script });
			}
			for (const auto& [script, place, kind, value, was] : a_wishes.all) {
				line(text, { "set", script, place.page, place.group, place.name, name(kind), value, was });
			}
			return text;
		}

		// A file with anything odd in it is not used at all.
		static Seen read_menus(std::string_view a_text)
		{
			Seen        seen;
			auto&       all = seen.menus;
			std::string page, group;
			each(a_text, menus, [&](const std::vector<std::string>& a_parts) {
				const auto& what = a_parts[0];
				if (what == "other") {
					need(a_parts, 2);
					seen.others.push_back(a_parts[1]);
					return;
				}
				if (what == "menu") {
					need(a_parts, 5);
					all.push_back({ a_parts[1], a_parts[2], a_parts[3], a_parts[4], {}, {} });
					page.clear();
					group.clear();
					return;
				}
				if (all.empty()) {
					wrong();
				}
				if (what == "page") {
					need(a_parts, 2);
					page = a_parts[1];
					group.clear();
				} else if (what == "group") {
					need(a_parts, 2);
					group = a_parts[1];
				} else if (what == "failed") {
					need(a_parts, 5);
					all.back().failed.push_back({ { a_parts[1], a_parts[2], a_parts[3] }, pick<Verdict>(verdicts, a_parts[4]) });
				} else {
					const auto kind = pick<Kind>(kinds, what);
					const bool list = kind == Kind::list;
					const std::size_t parts = kind == Kind::slider ? 8 : list || kind == Kind::color ? 5 : 4;
					need(a_parts, list ? std::max(parts, a_parts.size()) : parts);
					Option option{ { page, group, a_parts[1] }, kind, a_parts[2], a_parts[3], {}, {}, {}, {}, {}, false, -1 };
					if (parts > 4) {
						option.preset = a_parts[4];
					}
					if (kind == Kind::slider) {
						option.min = a_parts[5];
						option.max = a_parts[6];
						option.step = a_parts[7];
					} else if (list) {
						option.entries.assign(a_parts.begin() + 5, a_parts.end());
					}
					all.back().options.push_back(std::move(option));
				}
			});
			return seen;
		}

		static Wishes read_wishes(std::string_view a_text)
		{
			Wishes all;
			each(a_text, wishes, [&](const std::vector<std::string>& a_parts) {
				if (a_parts[0] == "off") {
					need(a_parts, a_parts.size() > 2 ? 5 : a_parts.size());
					all.off.push_back({ a_parts.size() > 1 ? a_parts[1] : "", {} });
					if (a_parts.size() > 2) {
						all.off.back().place = Place{ a_parts[2], a_parts[3], a_parts[4] };
					}
				} else if (a_parts[0] == "take") {
					need(a_parts, 1);
					all.take = true;
				} else if (a_parts[0] == "set") {
					need(a_parts, 8);
					all.all.push_back({ a_parts[1], { a_parts[2], a_parts[3], a_parts[4] }, pick<Kind>(kinds, a_parts[5]), a_parts[6], a_parts[7] });
				} else {
					wrong();
				}
			});
			return all;
		}

	private:
		static std::string_view name(Kind a_kind) { return kinds[static_cast<std::size_t>(a_kind)]; }

		[[noreturn]] static void wrong() { throw std::runtime_error("unknown text"); }

		static void need(const std::vector<std::string>& a_parts, std::size_t a_count)
		{
			if (a_parts.size() != a_count) {
				wrong();
			}
		}

		template <class T, std::size_t N>
		static T pick(const std::array<std::string_view, N>& a_names, const std::string& a_name)
		{
			const auto at = std::ranges::find(a_names, a_name);
			if (at == a_names.end()) {
				wrong();
			}
			return static_cast<T>(at - a_names.begin());
		}

		static void line(std::string& a_text, const std::vector<std::string_view>& a_parts)
		{
			for (const auto& part : a_parts) {
				if (&part != a_parts.data()) {
					a_text += '\t';
				}
				for (const char c : part) {
					switch (c) {
					case '\t':
						a_text += "\\t";
						break;
					case '\n':
						a_text += "\\n";
						break;
					case '\r':
						a_text += "\\r";
						break;
					case '\\':
						a_text += "\\\\";
						break;
					default:
						a_text += c;
					}
				}
			}
			a_text += '\n';
		}

		template <class F>
		static void each(std::string_view a_text, std::string_view a_first, F a_do)
		{
			for (std::size_t number = 1; !a_text.empty(); ++number) {
				const auto end = std::min(a_text.find('\n'), a_text.size());
				auto       line = a_text.substr(0, end);
				a_text.remove_prefix(std::min(end + 1, a_text.size()));
				if (line.ends_with('\r')) {
					line.remove_suffix(1);
				}
				try {
					if (number == 1) {
						if (line != a_first) {
							wrong();
						}
					} else if (!line.empty()) {
						a_do(split(line));
					}
				} catch (const std::runtime_error& e) {
					throw std::runtime_error("line " + std::to_string(number) + ": " + e.what());
				}
			}
		}

		static std::vector<std::string> split(std::string_view a_line)
		{
			std::vector<std::string> parts(1);
			for (std::size_t i = 0; i < a_line.size(); ++i) {
				if (a_line[i] == '\t') {
					parts.emplace_back();
				} else if (a_line[i] != '\\') {
					parts.back() += a_line[i];
				} else {
					const auto next = ++i < a_line.size() ? a_line[i] : ' ';
					const auto at = std::string_view{ "tnr\\" }.find(next);
					if (at == std::string_view::npos) {
						wrong();
					}
					parts.back() += "\t\n\r\\"[at];
				}
			}
			return parts;
		}
	};
}
