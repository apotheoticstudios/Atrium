// The part of the engine that knows nothing about the game: reads the list and chooses.
// The list is written by `atrium-looks write`, see `looks/src/list.rs`.
// SPDX-License-Identifier: GPL-3.0-only
// The extra permissions in EXCEPTIONS.md count too, see README.md.
#pragma once

#include <algorithm>
#include <charconv>
#include <cmath>
#include <cstdint>
#include <istream>
#include <optional>
#include <stdexcept>
#include <string>
#include <string_view>
#include <unordered_map>
#include <utility>
#include <vector>

namespace atrium
{
	struct Slider
	{
		std::string name;
		float       slim, heavy;
		// The body itself uses it for its weight, so it goes by the real one.
		bool steady = false;
	};

	struct Shape
	{
		std::string         name;
		std::vector<Slider> sliders;
	};

	struct Skin
	{
		std::string name;
		// Which file takes the place of which one in textures\actors\character.
		std::unordered_map<std::string, std::string> textures;
	};

	enum class Area
	{
		body,
		hands,
		feet,
		face
	};

	struct Part
	{
		Area        area;
		std::string texture;
	};

	struct Paint
	{
		std::string       name;
		std::vector<Part> parts;
	};

	// How many of all get one of these. Nobody gets anything from an empty one.
	struct Share
	{
		std::uint32_t            of;
		std::vector<std::size_t> choices;
	};
	using Shares = std::vector<Share>;

	struct Paints
	{
		std::uint32_t                chance;
		std::optional<std::uint32_t> color;
		Shares                       choices;
	};

	struct Look
	{
		// 'f', 'm', or '-' if the game picks it.
		char                sex;
		Shares              shapes, skins;
		std::vector<Paints> paints;
		// By how many percent they are smaller or taller at most.
		std::uint32_t height = 0;
		// By how many of 100 the shape is as for somebody slimmer or heavier at most.
		std::uint32_t vary = 0;
	};

	struct Npc
	{
		std::uint32_t              id;
		std::optional<std::size_t> look;
		// For somebody who is only there once, the same for all of their records.
		std::optional<std::uint32_t> person;
	};

	struct Plugin
	{
		std::string      name;
		std::vector<Npc> npcs;
		// Of adults. Only there if the player gets a shape.
		std::vector<std::uint32_t> races;
	};

	// The user has named a preset for the player, and it is for this sex.
	struct Player
	{
		char        sex;
		std::size_t shape;
	};

	struct List
	{
		std::vector<Shape>  shapes;
		std::vector<Skin>   skins;
		std::vector<Paint>  paints;
		std::vector<Look>   looks;
		std::vector<Plugin> plugins;

		std::optional<Player> player;
	};

	struct Chosen
	{
		struct Painted
		{
			const Part*                  part;
			std::optional<std::uint32_t> color;
		};

		const Shape*         shape = nullptr;
		const Skin*          skin = nullptr;
		std::vector<Painted> paints;
		// From 0 for slim to 1 for heavy.
		float weight = 0.0f;
		// How much of 1 this one is slimmer or heavier than that, only for the shape.
		float more = 0.0f;

		// The head, the body and the clothes have the real weight, so that they meet.
		float of(const Slider& a_slider) const
		{
			const auto at = a_slider.steady ? weight : std::clamp(weight + more, 0.0f, 1.0f);
			return std::lerp(a_slider.slim, a_slider.heavy, at);
		}
	};

	inline char lower(char a_char)
	{
		return a_char >= 'A' && a_char <= 'Z' ? static_cast<char>(a_char + 32) : a_char;
	}

	inline std::string lower(std::string_view a_text)
	{
		std::string text{ a_text };
		std::ranges::transform(text, text.begin(), [](char a_char) { return lower(a_char); });
		return text;
	}

	// Throws at the first line that is not as it should be. With half a list some NPCs would be
	// unknown, and with a wrong one the wrong ones known.
	class Reader
	{
	public:
		static List read(std::istream& a_file)
		{
			Reader      reader;
			std::string line;
			if (!next(a_file, line) || line != "Atrium looks 3") {
				throw std::runtime_error("this is not a list for this version of the engine");
			}
			while (!reader._ended && next(a_file, line)) {
				reader._fields = split(line, '\t');
				reader.add();
			}
			if (!reader._ended) {
				throw std::runtime_error("the end is missing");
			}
			return std::move(reader._list);
		}

	private:
		static bool next(std::istream& a_file, std::string& a_line)
		{
			if (!std::getline(a_file, a_line)) {
				return false;
			}
			if (a_line.ends_with('\r')) {
				a_line.pop_back();
			}
			return true;
		}

		static std::vector<std::string> split(std::string_view a_text, char a_at)
		{
			std::vector<std::string> all;
			for (;;) {
				const auto end = a_text.find(a_at);
				all.emplace_back(a_text.substr(0, end));
				if (end == std::string_view::npos) {
					return all;
				}
				a_text.remove_prefix(end + 1);
			}
		}

		[[noreturn]] void wrong() const
		{
			std::string line;
			for (const auto& field : _fields) {
				line += field + ' ';
			}
			throw std::runtime_error("cannot read the line: " + line);
		}

		template <class T, class... How>
		T number(std::string_view a_text, How... a_how) const
		{
			T          value{};
			const auto end = a_text.data() + a_text.size();
			const auto [at, error] = std::from_chars(a_text.data(), end, value, a_how...);
			if (error != std::errc{} || at != end) {
				wrong();
			}
			return value;
		}

		// "0,2", or "-" for none.
		template <class T>
		std::vector<std::size_t> numbers(const std::string& a_text, const std::vector<T>& a_of) const
		{
			std::vector<std::size_t> all;
			if (a_text == "-") {
				return all;
			}
			for (const auto& text : split(a_text, ',')) {
				all.push_back(number<std::size_t>(text));
				if (all.back() >= a_of.size()) {
					wrong();
				}
			}
			return all;
		}

		// "0,2" if each is for as many, or "4000:0,2;1000:1;5000:-" with the share of each.
		template <class T>
		Shares shares(const std::string& a_text, const std::vector<T>& a_of) const
		{
			if (a_text == "-") {
				return {};
			}
			if (a_text.find(':') == std::string::npos) {
				return { { 1, numbers(a_text, a_of) } };
			}
			Shares all;
			for (const auto& text : split(a_text, ';')) {
				const auto parts = split(text, ':');
				if (parts.size() != 2) {
					wrong();
				}
				all.push_back({ number<std::uint32_t>(parts[0]), numbers(parts[1], a_of) });
				// All together are 100 times 100, so nothing here can become too large.
				if (all.back().of == 0 || all.back().of > 10000 || all.size() > 10000) {
					wrong();
				}
			}
			return all;
		}

		template <class T>
		T& last(std::vector<T>& a_of) const
		{
			if (a_of.empty()) {
				wrong();
			}
			return a_of.back();
		}

		bool is(std::string_view a_kind, std::size_t a_values) const
		{
			return _fields[0] == a_kind && _fields.size() == a_values + 1;
		}

		void add()
		{
			auto& f = _fields;
			if (is("shape", 1)) {
				_list.shapes.push_back({ f[1], {} });
			} else if (is("slider", 3) || is("steady", 3)) {
				last(_list.shapes).sliders.push_back({ f[1], number<float>(f[2]), number<float>(f[3]), f[0] == "steady" });
			} else if (is("skin", 1)) {
				_list.skins.push_back({ f[1], {} });
			} else if (is("texture", 2)) {
				last(_list.skins).textures.emplace(f[1], f[2]);
			} else if (is("paint", 1)) {
				_list.paints.push_back({ f[1], {} });
			} else if (is("part", 2)) {
				last(_list.paints).parts.push_back({ area(f[1]), f[2] });
			} else if (is("look", 3)) {
				if (f[1] != "f" && f[1] != "m" && f[1] != "-") {
					wrong();
				}
				_list.looks.push_back({ f[1][0], shares(f[2], _list.shapes), shares(f[3], _list.skins), {} });
			} else if (is("paints", 3)) {
				std::optional<std::uint32_t> color;
				if (f[2] != "-") {
					color = number<std::uint32_t>(f[2], 16);
				}
				last(_list.looks).paints.push_back({ number<std::uint32_t>(f[1]), color, shares(f[3], _list.paints) });
			} else if (is("vary", 1)) {
				auto& vary = last(_list.looks).vary;
				vary = number<std::uint32_t>(f[1]);
				if (vary == 0 || vary > 100) {
					wrong();
				}
			} else if (is("height", 1)) {
				auto& height = last(_list.looks).height;
				height = number<std::uint32_t>(f[1]);
				// As `MOST_HEIGHTS` in `rules.rs`.
				if (height == 0 || height > 10) {
					wrong();
				}
			} else if (is("player", 2)) {
				const auto shape = numbers(f[2], _list.shapes);
				if ((f[1] != "f" && f[1] != "m") || shape.size() != 1 || _list.player) {
					wrong();
				}
				_list.player = { f[1][0], shape.front() };
			} else if (is("plugin", 1)) {
				_list.plugins.push_back({ f[1], {}, {} });
			} else if (is("npc", 2) || is("npc", 3)) {
				const auto                 look = numbers(f[2], _list.looks);
				std::optional<std::size_t> only;
				if (!look.empty()) {
					only = look.front();
				}
				std::optional<std::uint32_t> person;
				if (f.size() == 4) {
					person = number<std::uint32_t>(f[3], 16);
				}
				last(_list.plugins).npcs.push_back({ number<std::uint32_t>(f[1], 16), only, person });
				++_count;
			} else if (is("race", 1)) {
				last(_list.plugins).races.push_back(number<std::uint32_t>(f[1], 16));
				++_count;
			} else if (is("end", 1)) {
				if (number<std::size_t>(f[1]) != _count) {
					wrong();
				}
				_ended = true;
			} else {
				wrong();
			}
		}

		Area area(std::string_view a_name) const
		{
			if (a_name == "body") {
				return Area::body;
			}
			if (a_name == "hands") {
				return Area::hands;
			}
			if (a_name == "feet") {
				return Area::feet;
			}
			if (a_name == "face") {
				return Area::face;
			}
			wrong();
		}

		List                     _list;
		std::vector<std::string> _fields;
		std::size_t              _count = 0;
		bool                     _ended = false;
	};

	// The list is in UTF-8, and the game names files and plugins in the code page of Windows. All other
	// names stay: the tool rolls with those of shapes, skins and paints, and meshes have the sliders like this.
	void name_files(List& a_list, const auto& a_as_in_game)
	{
		for (auto& skin : a_list.skins) {
			std::unordered_map<std::string, std::string> textures;
			for (const auto& [place, file] : skin.textures) {
				textures.emplace(a_as_in_game(place), a_as_in_game(file));
			}
			skin.textures = std::move(textures);
		}
		for (auto& paint : a_list.paints) {
			for (auto& part : paint.parts) {
				part.texture = a_as_in_game(part.texture);
			}
		}
		for (auto& plugin : a_list.plugins) {
			plugin.name = a_as_in_game(plugin.name);
		}
	}

	// FNV-1a, so that an NPC gets the same each time, also in the next version. The tool rolls the
	// same in `looks/src/dice.rs`.
	inline std::uint32_t dice(std::uint32_t a_who, std::string_view a_what)
	{
		std::uint32_t all = 0x811C9DC5;
		const auto    add = [&](std::uint8_t a_byte) { all = (all ^ a_byte) * 0x01000193; };
		for (int i = 0; i < 4; ++i) {
			add(static_cast<std::uint8_t>(a_who >> (8 * i)));
		}
		for (const char c : a_what) {
			add(static_cast<std::uint8_t>(c));
		}
		// The lowest bits of FNV are poor, and they decide here.
		all ^= all >> 16;
		all *= 0x45D9F3B;
		return all ^ (all >> 16);
	}

	// What the height of somebody is multiplied with. Two rolls, so that most are near the middle.
	inline float height_of(const Look& a_look, std::uint32_t a_who)
	{
		const auto most = a_look.height;
		const auto percent = 100 - most + dice(a_who, "height") % (most + 1) + dice(a_who, "more height") % (most + 1);
		return static_cast<float>(percent) / 100.0f;
	}

	struct Height
	{
		// That of the plugins.
		float before;
		float ours;

		// Ours again if the game has brought back that of the plugins. A third one is from another mod.
		float kept(float a_now) const { return a_now == before ? ours : a_now; }
	};

	// First which share, and then which one of it. There each choice rolls for itself, and the highest
	// wins. So a new one only changes the NPCs that get it, and one that has gone only those who had it.
	template <class T>
	std::optional<std::size_t> one_of(const Shares& a_shares, const std::vector<T>& a_of, std::uint32_t a_who, const std::string& a_what)
	{
		std::uint32_t all = 0;
		for (const auto& share : a_shares) {
			all += share.of;
		}
		if (all == 0) {
			return std::nullopt;
		}
		auto at = dice(a_who, "kind of " + a_what) % all;
		for (const auto& [of, choices] : a_shares) {
			if (at >= of) {
				at -= of;
				continue;
			}
			const auto best = std::ranges::max_element(choices, {}, [&](std::size_t a_at) { return dice(a_who, a_what + ' ' + a_of[a_at].name); });
			return best == choices.end() ? std::nullopt : std::optional{ *best };
		}
		return std::nullopt;
	}

	// `a_who` must stay the same for an NPC, and `a_sex` is the one in the game.
	inline Chosen choose(const List& a_list, const Look& a_look, char a_sex, std::uint32_t a_who)
	{
		Chosen chosen;
		if (a_look.sex == a_sex) {
			if (const auto shape = one_of(a_look.shapes, a_list.shapes, a_who, "shape")) {
				chosen.shape = &a_list.shapes[*shape];
				const auto vary = static_cast<int>(a_look.vary);
				chosen.more = static_cast<float>(static_cast<int>(dice(a_who, "weight") % (2 * vary + 1)) - vary) / 100.0f;
			}
		}
		if (const auto skin = one_of(a_look.skins, a_list.skins, a_who, "skin")) {
			chosen.skin = &a_list.skins[*skin];
		}
		std::vector<std::size_t> used;
		for (std::size_t i = 0; i < a_look.paints.size(); ++i) {
			const auto& paints = a_look.paints[i];
			const auto  name = "paint" + std::to_string(i);
			if (dice(a_who, "chance of " + name) % 100 >= paints.chance) {
				continue;
			}
			const auto paint = one_of(paints.choices, a_list.paints, a_who, name);
			if (!paint || std::ranges::find(used, *paint) != used.end()) {
				continue;
			}
			used.push_back(*paint);
			for (const auto& part : a_list.paints[*paint].parts) {
				chosen.paints.push_back({ &part, paints.color });
			}
		}
		return chosen;
	}

	// What is known about one of the records that an NPC is made from.
	struct Origin
	{
		// In the list of adults, and changed only by plugins that the tool has read.
		bool                       sure;
		std::optional<std::size_t> look;
	};

	// For races that a mod made without the mark for children.
	inline bool is_childish(std::string_view a_race)
	{
		return lower(a_race).find("child") != std::string::npos;
	}

	// Who gets something at all. A child never does, whatever the list says, and neither does
	// anyone who is only partly known.
	inline const Look* look_of(const List& a_list, bool a_child, const std::vector<Origin>& a_origins)
	{
		if (a_child || !std::ranges::all_of(a_origins, &Origin::sure)) {
			return nullptr;
		}
		for (const auto& origin : a_origins) {
			if (origin.look) {
				return &a_list.looks[*origin.look];
			}
		}
		return nullptr;
	}

	// The same for the player, who only gets the shape that the user has named. `a_known` is for a
	// race that adults have, changed only by plugins that the tool has read. Children are not taller
	// than the limit, which is that of the tool.
	inline const Shape* shape_of_player(const List& a_list, bool a_child, bool a_known, float a_height, char a_sex)
	{
		const bool adult = !a_child && a_known && a_height > 0.86f;
		return adult && a_list.player && a_list.player->sex == a_sex ? &a_list.shapes[a_list.player->shape] : nullptr;
	}

	// The part of an ID that stays when the load order changes.
	inline std::uint32_t lasting(std::uint32_t a_id)
	{
		return a_id >> 24 == 0xFE ? a_id & 0xFFF : a_id & 0xFFFFFF;
	}

	// The path below the folder `textures`, in lower case and with single backslashes.
	inline std::string below_textures(std::string_view a_path)
	{
		std::string path;
		for (const char c : a_path) {
			const char same = c == '/' ? '\\' : lower(c);
			if (same != '\\' || (!path.empty() && path.back() != '\\')) {
				path.push_back(same);
			}
		}
		for (const std::string_view folder : { "data\\", "textures\\" }) {
			if (path.starts_with(folder)) {
				path.erase(0, folder.size());
			}
		}
		return path;
	}

	// How the list names the texture that is to be replaced, or nothing for one that never is.
	inline std::string place_of(std::string_view a_path)
	{
		constexpr std::string_view folder = "actors\\character\\";
		const auto                 path = below_textures(a_path);
		return path.starts_with(folder) ? path.substr(folder.size()) : std::string{};
	}

	// Whether a folder has the skin of one sex of a people in the game, as `female` or `nordmale`.
	inline bool is_of_people(std::string_view a_folder)
	{
		if (a_folder == "femaleorc" || a_folder == "femaleold" || a_folder == "maleold") {
			return true;
		}
		constexpr std::string_view peoples[]{ "", "argonian", "breton", "darkelf", "highelf", "imperial", "khajiit", "nord", "orc", "redguard", "woodelf" };
		return std::ranges::any_of(peoples, [&](std::string_view a_people) {
			const auto sex = a_folder.starts_with(a_people) ? a_folder.substr(a_people.size()) : std::string_view{};
			return sex == "female" || sex == "male";
		});
	}

	// The place in the folders of the game for a file of a race from a mod, as in
	// `<race>\female\femalebody_1.dds`, or nothing. RSV can have one more folder for the age.
	inline std::string place_of_race(std::string_view a_place)
	{
		const auto file = a_place.rfind('\\');
		if (file == std::string_view::npos) {
			return {};
		}
		const auto race = a_place.rfind('\\', file - 1);
		const bool is_deeper = race != a_place.find('\\');
		if ((is_deeper && !a_place.starts_with("rsv\\")) || !is_of_people(a_place.substr(race + 1, file - race - 1))) {
			return {};
		}
		return std::string{ a_place.substr(race + 1) };
	}

	// Whether only some NPCs have this texture as their skin, as followers from mods do. With a pack
	// for the rest of them, the neck would show it. The folders are those of OSkin NG 1.3.0.
	inline bool is_own_skin(const Skin& a_skin, std::string_view a_path)
	{
		const auto path = below_textures(a_path);
		// The last two are parts that some mods add to everybody.
		if (path.empty() || path.contains("genital") || path.contains("goamear")) {
			return false;
		}
		if (const auto place = place_of(path); !place.empty()) {
			constexpr std::string_view of_all[]{ "beards", "character assets", "eyes", "facegendata", "facemods", "femalebrows", "gore", "hair", "malebrows", "manekin", "mouth", "overlays", "slavetats", "sos", "werewolf" };
			const auto                 folder = std::string_view{ place }.substr(0, place.find('\\'));
			if (std::ranges::find(of_all, folder) != std::end(of_all) || is_of_people(folder) || !place_of_race(place).empty()) {
				return false;
			}
		} else {
			constexpr std::string_view of_all[]{ "actors\\", "armor\\", "atrium looks\\", "clothes\\", "oskin\\", "!ube\\", "[trx]" };
			if (std::ranges::any_of(of_all, [&](std::string_view a_start) { return path.starts_with(a_start); })) {
				return false;
			}
		}
		// The folder of a mod that is used as a pack.
		return std::ranges::none_of(a_skin.textures, [&](const auto& a_texture) { return below_textures(a_texture.second) == path; });
	}

	// The file of a skin for this place, or null. A pack can have one for each step from slim to heavy,
	// numbered as in `femalebody_1.dds`.
	// The tool leaves no gap between them.
	inline const std::string* file_for(const Skin& a_skin, const std::string& a_place, float a_weight)
	{
		const auto find = [&](const std::string& a_name) {
			const auto found = a_skin.textures.find(a_name);
			return found == a_skin.textures.end() ? nullptr : &found->second;
		};
		// The first number between an underscore and an underscore or the ending.
		for (auto at = a_place.find('_', a_place.rfind('\\') + 1); at != std::string::npos; at = a_place.find('_', at + 1)) {
			const auto end = a_place.find_first_not_of("0123456789", at + 1);
			if (end == at + 1 || end == std::string::npos || (a_place[end] != '_' && a_place[end] != '.')) {
				continue;
			}
			const auto step = [&](long a_step) {
				return a_place.substr(0, at + 1) + std::to_string(a_step) + a_place.substr(end);
			};
			long steps = 0;
			while (find(step(steps + 1))) {
				++steps;
			}
			if (steps > 0) {
				return find(step(1 + std::lround(a_weight * static_cast<float>(steps - 1))));
			}
			break;
		}
		if (const auto file = find(a_place)) {
			return file;
		}
		const auto place = place_of_race(a_place);
		return place.empty() ? nullptr : file_for(a_skin, place, a_weight);
	}

	// The names of the nodes for paints in RaceMenu, as in "Body [Ovl5]".
	inline constexpr std::string_view kNodes[]{ "Body [Ovl", "Hands [Ovl", "Feet [Ovl", "Face [Ovl" };

	inline std::string node_name(Area a_area, std::uint32_t a_node)
	{
		return std::string{ kNodes[static_cast<std::size_t>(a_area)] } + std::to_string(a_node) + ']';
	}

	inline std::optional<std::pair<Area, std::uint32_t>> node_of(std::string_view a_name)
	{
		for (const auto area : { Area::body, Area::hands, Area::feet, Area::face }) {
			const auto start = kNodes[static_cast<std::size_t>(area)];
			if (a_name.starts_with(start)) {
				std::uint32_t node = 0;
				std::from_chars(a_name.data() + start.size(), a_name.data() + a_name.size(), node);
				if (node_name(area, node) == a_name) {
					return std::pair{ area, node };
				}
			}
		}
		return std::nullopt;
	}

	// The paint for a node. The first paint goes to the last node
	// that is free, since players and other mods start with the first one.
	inline const Chosen::Painted* paint_for(const Chosen& a_chosen, Area a_area, std::uint32_t a_node,
		std::uint32_t a_nodes, const auto& a_is_taken)
	{
		auto paint = a_chosen.paints.begin();
		for (auto node = a_nodes; node-- > 0;) {
			if (a_is_taken(node)) {
				continue;
			}
			paint = std::find_if(paint, a_chosen.paints.end(),
				[&](const auto& a_paint) { return a_paint.part->area == a_area; });
			if (paint == a_chosen.paints.end()) {
				return nullptr;
			}
			if (node == a_node) {
				return &*paint;
			}
			++paint;
		}
		return nullptr;
	}
}
