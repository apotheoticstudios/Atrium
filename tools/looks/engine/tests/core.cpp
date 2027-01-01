// Tests of core.h, without the game. `sample.txt` is written by a test of the tool, so both sides
// are tested with the same list.
// SPDX-License-Identifier: GPL-3.0-only
// The extra permissions in EXCEPTIONS.md count too, see README.md.
#include "../src/core.h"

#include <array>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <set>
#include <sstream>

using namespace atrium;

#define CHECK(what)                                                  \
	if (!(what)) {                                                   \
		std::printf("%s:%d is wrong: %s\n", __FILE__, __LINE__, #what); \
		std::exit(1);                                                \
	}

static List read(const std::string& a_text)
{
	std::istringstream text{ a_text };
	return Reader::read(text);
}

static bool refuses(const std::string& a_text)
{
	try {
		read(a_text);
	} catch (const std::runtime_error&) {
		return true;
	}
	return false;
}

static void reads_what_the_tool_writes(const std::string& a_sample)
{
	const auto list = read(a_sample);
	CHECK(list.shapes.size() == 3 && list.shapes[0].name == "Slim");
	CHECK(list.shapes[0].sliders.size() == 4 && list.shapes[0].sliders[2].name == "Waist");
	CHECK(list.shapes[0].sliders[2].slim == 0.0f && list.shapes[0].sliders[2].heavy == -0.2f);
	CHECK(list.skins.size() == 1);
	CHECK(list.skins[0].textures.at("femalebody_1.dds") == "textures\\oskin\\fair\\femalebody_1.dds");
	CHECK(list.paints.size() == 4 && list.paints[0].parts.size() == 2);
	CHECK(list.paints[0].parts[1].area == Area::hands && list.paints[3].parts[0].area == Area::face);
	CHECK(list.looks.size() == 4 && list.looks[0].sex == 'f' && list.looks[1].sex == 'm' && list.looks[1].height == 4);
	CHECK(list.looks[0].paints.size() == 2 && !list.looks[0].paints[0].color);
	CHECK(list.looks[0].paints[1].color == 0x7A1F1F && list.looks[0].paints[1].chance == 30);
	CHECK(list.plugins.size() == 3 && list.plugins[1].name == "Gerda.esp" && list.plugins[2].npcs.empty());
	// Only the four adults who are people, and one who is made from them.
	std::set<std::uint32_t> ids;
	for (const auto& npc : list.plugins[0].npcs) {
		ids.insert(npc.id);
	}
	CHECK((ids == std::set<std::uint32_t>{ 0xA01, 0xA02, 0xA03, 0xC04 }));
	CHECK(list.plugins[1].npcs[0].id == 0x812 && list.plugins[1].npcs[0].look == 3);
	CHECK(list.player && list.player->sex == 'f' && list.shapes[list.player->shape].name == "Strong");
	CHECK((list.plugins[0].races == std::vector<std::uint32_t>{ 0x901, 0x902 }) && list.plugins[1].races.empty());
}

static void refuses_what_is_wrong(const std::string& a_sample)
{
	const std::string first = "Atrium looks 3\n";
	CHECK(read(first + "end\t0\n").plugins.empty());
	CHECK(read("Atrium looks 3\r\nplugin\tA.esp\r\nnpc\tA\t-\r\nend\t1\r\n").plugins[0].name == "A.esp");
	const auto plain = read(first + "plugin\tA.esp\nnpc\tA\t-\nend\t1\n").plugins[0].npcs[0];
	CHECK(!plain.look && !plain.person);
	CHECK(read(first + "plugin\tA.esp\nnpc\tA\t-\t1F\nend\t1\n").plugins[0].npcs[0].person == 0x1F);
	for (const auto* wrong : {
			 "", "end\t1\n", "npc\tA\t-\nend\t1\n", "plugin\tA\nnpc\tA\t0\nend\t1\n", "plugin\tA\nnpc\tX\t-\nend\t1\n",
			 "plugin\tA\nnpc\tA\nend\t1\n", "plugin\tA\nnpc\tA\t-\t\nend\t1\n", "plugin\tA\nnpc\tA\t-\tX\nend\t1\n", "plugin\tA\nnpc\tA\t-\t1\t1\nend\t1\n", "plugin\tA\nnpc\tAg\t-\nend\t1\n", "slider\tA\t0\t0\nend\t0\n", "shape\tA\nslider\tA\t0\tb\nend\t0\n",
			 "height\t4\nend\t0\n", "look\tf\t-\t-\nheight\nend\t0\n", "look\tf\t-\t-\nheight\t0\nend\t0\n", "look\tf\t-\t-\nheight\t11\nend\t0\n", "vary\t4\nend\t0\n", "look\tf\t-\t-\nvary\t0\nend\t0\n", "look\tf\t-\t-\nvary\t101\nend\t0\n", "steady\tA\t0\t0\nend\t0\n", "texture\ta\tb\nend\t0\n", "part\tbody\ta\nend\t0\n", "paint\tA\npart\ttail\ta\nend\t0\n",
			 "shape\tA\nlook\tf\t1:0;\t-\nend\t0\n", "shape\tA\nlook\tf\t0:0\t-\nend\t0\n", "shape\tA\nlook\tf\t1:1\t-\nend\t0\n", "shape\tA\nlook\tf\t10001:0\t-\nend\t0\n", "shape\tA\nlook\tf\t1:0:0\t-\nend\t0\n",
			 "look\tx\t-\t-\nend\t0\n", "look\tf\t0\t-\nend\t0\n", "look\tf\t-\t0\nend\t0\n",
			 "paints\t100\t-\t-\nend\t0\n", "look\tf\t-\t-\npaints\t100\t-\t0\nend\t0\n",
			 "look\tf\t-\t-\npaints\t100\tred\t-\nend\t0\n", "child\tA\nend\t0\n", "\nend\t0\n",
			 "player\tf\t0\nend\t0\n", "shape\tA\nplayer\tx\t0\nend\t0\n", "shape\tA\nplayer\tf\t-\nend\t0\n",
			 "shape\tA\nplayer\tf\t0,0\nend\t0\n", "shape\tA\nplayer\tf\t0\nplayer\tm\t0\nend\t0\n",
			 "race\tA\nend\t1\n", "plugin\tA\nrace\tA\nend\t0\n", "plugin\tA\nrace\tX\nend\t1\n" }) {
		if (!refuses(first + wrong)) {
			std::printf("reads: %s\n", wrong);
			std::exit(1);
		}
	}
	CHECK(refuses("Atrium looks 2\nend\t0\n"));
	// A file that ends too early, at whatever place. Only the last line break is not needed.
	for (std::size_t size = 0; size + 2 < a_sample.size(); ++size) {
		CHECK(refuses(a_sample.substr(0, size)));
	}
}

static void chooses_the_same_each_time(const std::string& a_sample)
{
	const auto  list = read(a_sample);
	const auto& women = list.looks[2];
	int         slim = 0, painted = 0;
	for (std::uint32_t who = 0; who < 10000; ++who) {
		const auto chosen = choose(list, women, 'f', who);
		const auto again = choose(list, women, 'f', who);
		CHECK(chosen.shape && chosen.shape == again.shape && chosen.paints.size() == again.paints.size());
		slim += chosen.shape->name == "Slim";
		painted += !chosen.paints.empty();
		CHECK(!chosen.skin);
		// A shape for women is never on a man.
		CHECK(!choose(list, women, 'm', who).shape);
	}
	CHECK(slim > 4800 && slim < 5200);
	CHECK(painted > 2800 && painted < 3200);
	CHECK(dice(1, "shape") == dice(1, "shape") && dice(1, "shape") != dice(2, "shape"));

	// The tool names what somebody gets before the game does, so it rolls the same in `dice.rs`.
	CHECK(dice(0, "") == 0xA154C6D4 && dice(0x1A2B3, "shape Slim") == 0xFDB9E781);
	CHECK(dice(0xFFFFFFFF, "skin Sch\xC3\xB6n") == 0x71D7AE8D);
	const std::vector<Shape> four_shapes{ { "Slim", {} }, { "Strong", {} }, { "Tall", {} }, { "Sch\xC3\xB6n", {} } };
	const std::size_t        first[]{ 0, 3, 3, 0, 0, 2, 1, 2, 1, 1, 1, 3 };
	// With shares, -1 is for nothing.
	const int shared[]{ -1, -1, -1, -1, 1, 1, 1, 1, 0, 1, 1, -1 };
	for (std::uint32_t who = 1; who <= 12; ++who) {
		CHECK(one_of({ { 1, { 0, 1, 2, 3 } } }, four_shapes, who, "shape") == first[who - 1]);
		const auto one = one_of({ { 5000, { 1 } }, { 2000, { 0, 2 } }, { 3000, {} } }, four_shapes, who, "shape");
		CHECK((one ? static_cast<int>(*one) : -1) == shared[who - 1]);
	}

	// One more choice, wherever it stands: nobody changes between the old ones. The same for paints.
	const auto more = [](const char* a_shapes, const char* a_numbers) {
		return read(std::string("Atrium looks 3\n") + a_shapes + "look\tf\t" + a_numbers + "\t" + a_numbers + "\npaints\t100\t-\t" + a_numbers + "\nend\t0\n");
	};
	const auto three = more("shape\tA\nshape\tB\nshape\tC\nskin\tA\nskin\tB\nskin\tC\npaint\tA\npart\tbody\ta\npaint\tB\npart\tbody\tb\npaint\tC\npart\tbody\tc\n", "0,1,2");
	const auto four = more("shape\tNew\nshape\tC\nshape\tA\nshape\tB\nskin\tNew\nskin\tC\nskin\tA\nskin\tB\npaint\tNew\npart\tbody\tn\npaint\tC\npart\tbody\tc\npaint\tA\npart\tbody\ta\npaint\tB\npart\tbody\tb\n", "0,1,2,3");
	int        new_shapes = 0, new_skins = 0, new_paints = 0;
	for (std::uint32_t who = 0; who < 10000; ++who) {
		const auto before = choose(three, three.looks[0], 'f', who);
		const auto after = choose(four, four.looks[0], 'f', who);
		const bool shape = after.shape->name == "New", skin = after.skin->name == "New", paint = after.paints[0].part->texture == "n";
		CHECK(shape || after.shape->name == before.shape->name);
		CHECK(skin || after.skin->name == before.skin->name);
		CHECK(paint || after.paints[0].part->texture == before.paints[0].part->texture);
		new_shapes += shape;
		new_skins += skin;
		new_paints += paint;
	}
	for (const int all : { new_shapes, new_skins, new_paints }) {
		CHECK(all > 2300 && all < 2700);
	}

	const auto twice = read(
		"Atrium looks 3\npaint\tA\npart\tbody\ta\nlook\t-\t-\t-\npaints\t100\t-\t0\npaints\t100\t-\t0\nend\t0\n");
	CHECK(choose(twice, twice.looks[0], 'f', 7).paints.size() == 1);

	// With a share for each kind: a quarter is slim, half are not, and all others keep what they have.
	const auto by_kind = read("Atrium looks 3\nshape\tSlim\nshape\tA\nshape\tB\nskin\tFair\npaint\tA\npart\tbody\ta\npaint\tB\npart\tbody\tb\nlook\tf\t2500:0;5000:1,2;2500:-\t100:0;900:-\npaints\t50\t-\t1000:0;3000:1\nend\t0\n");
	int        counts[7]{};
	for (std::uint32_t who = 0; who < 10000; ++who) {
		const auto chosen = choose(by_kind, by_kind.looks[0], 'f', who);
		++counts[chosen.shape ? chosen.shape - by_kind.shapes.data() : 3];
		counts[4] += chosen.skin != nullptr;
		if (!chosen.paints.empty()) {
			++counts[chosen.paints[0].part->texture == "a" ? 5 : 6];
		}
	}
	const int expected[7]{ 2500, 2500, 2500, 2500, 1000, 1250, 3750 };
	for (int i = 0; i < 7; ++i) {
		CHECK(std::abs(counts[i] - expected[i]) < 200);
	}
}

static void heights_differ_a_little()
{
	const auto           list = read("Atrium looks 3\nlook\tf\t-\t-\nheight\t4\nlook\tf\t-\t-\nlook\tf\t-\t-\nheight\t10\nend\t0\n");
	std::array<int, 105> all{};
	double               sum = 0;
	float                least = 1, most = 1;
	for (std::uint32_t who = 0; who < 25000; ++who) {
		least = std::min(least, height_of(list.looks[2], who));
		most = std::max(most, height_of(list.looks[2], who));
		const auto height = height_of(list.looks[0], who);
		CHECK(height >= 0.96f && height <= 1.04f && height == height_of(list.looks[0], who));
		CHECK(height_of(list.looks[1], who) == 1.0f);
		++all[static_cast<std::size_t>(std::lround(height * 100))];
		sum += height;
	}
	CHECK(least == 0.9f && most == 1.1f);
	// Nobody is smaller on the whole, most are near the middle, and some are at each end.
	CHECK(std::abs(sum / 25000 - 1.0) < 0.001);
	CHECK(all[100] > 4500 && all[100] < 5500 && all[96] > 800 && all[96] < 1200 && all[104] > 800 && all[104] < 1200);
}

static void one_shape_is_a_little_different_for_each()
{
	const auto  list = read("Atrium looks 3\nshape\tA\nslider\tArms\t0\t1\nsteady\tAnkles\t0\t1\nlook\tf\t0\t-\nvary\t15\nlook\tf\t0\t-\nend\t0\n");
	const auto& sliders = list.shapes[0].sliders;
	float       least = 1.0f, most = 0.0f;
	double      sum = 0;
	for (std::uint32_t who = 0; who < 10000; ++who) {
		auto chosen = choose(list, list.looks[0], 'f', who);
		CHECK(chosen.more == choose(list, list.looks[0], 'f', who).more);
		chosen.weight = 0.5f;
		const auto arms = chosen.of(sliders[0]);
		least = std::min(least, arms);
		most = std::max(most, arms);
		sum += arms;
		// Where the body meets the feet, it must not.
		CHECK(chosen.of(sliders[1]) == 0.5f);
		chosen.weight = who % 2 ? 1.0f : 0.0f;
		CHECK(chosen.of(sliders[0]) >= 0.0f && chosen.of(sliders[0]) <= 1.0f);
		CHECK(choose(list, list.looks[1], 'f', who).more == 0.0f);
	}
	CHECK(std::abs(least - 0.35f) < 0.001f && std::abs(most - 0.65f) < 0.001f && std::abs(sum / 10000 - 0.5) < 0.005);
}

static void a_height_stays_after_each_loading()
{
	const Height height{ 1.05f, 1.05f * 0.97f };
	float        now = height.kept(height.before);
	CHECK(now == height.ours);
	// Nobody gets smaller each time.
	now = height.kept(now);
	CHECK(now == height.ours);
	CHECK(height.kept(0.9f) == 0.9f);
}

static void names_textures_as_the_list_does()
{
	CHECK(place_of("Data\\Textures\\Actors\\Character\\Female\\FemaleBody_1.dds") == "female\\femalebody_1.dds");
	CHECK(place_of("actors/character//female/femalebody_1.dds") == "female\\femalebody_1.dds");
	CHECK(below_textures("\\textures\\OSkin\\Fair\\a.dds") == "oskin\\fair\\a.dds");
	// What is somewhere else is no skin of the game.
	CHECK(place_of("textures\\oskin\\female\\femalebody_1.dds") == "" && place_of("") == "");
}

static void a_skin_can_have_steps_of_weight()
{
	Skin skin;
	for (const std::string place : { "body_1.dds", "body_2.dds", "body_3.dds", "body_5.dds", "body_1_msn.dds", "3_1\\head.dds", "hand_x.dds", "foot_2.dds",
			 "a_1_b\\nail.dds", "a_2_b\\nail.dds", "arm__1.dds", "arm__2.dds", "leg_1x.dds", "leg_2x.dds" }) {
		skin.textures["female\\" + place] = place;
	}
	const auto is = [&](const std::string& a_place, float a_weight, std::string_view a_file) {
		const auto file = file_for(skin, "female\\" + a_place, a_weight);
		return file ? *file == a_file : a_file.empty();
	};
	CHECK(is("body_1.dds", 0.0f, "body_1.dds") && is("body_1.dds", 0.24f, "body_1.dds"));
	CHECK(is("body_1.dds", 0.26f, "body_2.dds") && is("body_1.dds", 0.74f, "body_2.dds"));
	CHECK(is("body_1.dds", 0.76f, "body_3.dds") && is("body_1.dds", 1.0f, "body_3.dds"));
	CHECK(is("body_3.dds", 0.0f, "body_1.dds"));
	// One file is for all of them.
	CHECK(is("body_1_msn.dds", 1.0f, "body_1_msn.dds") && is("body_7_msn.dds", 0.5f, "body_1_msn.dds"));
	CHECK(is("3_1\\head.dds", 1.0f, "3_1\\head.dds") && is("hand_x.dds", 1.0f, "hand_x.dds"));
	CHECK(is("a_1_b\\nail.dds", 1.0f, "a_1_b\\nail.dds") && is("leg_1x.dds", 1.0f, "leg_1x.dds"));
	CHECK(is("arm__1.dds", 1.0f, "arm__2.dds"));
	CHECK(is("foot_2.dds", 1.0f, "foot_2.dds") && is("foot_1.dds", 1.0f, "") && is("nose.dds", 1.0f, ""));
}

static void races_of_mods_get_skins()
{
	Skin skin;
	for (const std::string place : { "female\\body_1.dds", "female\\body_2.dds", "nordmale\\head.dds", "elf\\male\\body_1.dds", "male\\body_1.dds", "elf\\male\\head.dds", "male\\head.dds" }) {
		skin.textures[place] = place;
	}
	const auto is = [&](const std::string& a_place, float a_weight, std::string_view a_file) {
		const auto file = file_for(skin, a_place, a_weight);
		return file ? *file == a_file : a_file.empty();
	};
	CHECK(is("elf\\female\\body_1.dds", 0.0f, "female\\body_1.dds") && is("elf\\female\\body_1.dds", 1.0f, "female\\body_2.dds"));
	CHECK(is("elf\\male\\body_1.dds", 0.0f, "elf\\male\\body_1.dds") && is("orc\\male\\body_1.dds", 0.0f, "male\\body_1.dds"));
	CHECK(is("elf\\male\\head.dds", 0.0f, "elf\\male\\head.dds") && is("orc\\male\\head.dds", 0.0f, "male\\head.dds"));
	CHECK(is("rsv\\old\\nordmale\\head.dds", 0.0f, "nordmale\\head.dds") && is("rsv\\nordmale\\head.dds", 0.0f, "nordmale\\head.dds"));
	CHECK(is("npc\\old\\nordmale\\head.dds", 0.0f, "") && is("elf\\body\\body_1.dds", 0.0f, "") && is("head.dds", 0.0f, "") && is("female", 0.0f, ""));
}

static void a_skin_of_their_own_is_known()
{
	Skin skin;
	skin.textures["female\\femalebody_1.dds"] = "textures\\Linked\\Body.dds";
	const auto all = [&](bool a_own, std::initializer_list<const char*> a_paths) {
		return std::ranges::all_of(a_paths, [&](const char* a_path) {
			const bool is_right = is_own_skin(skin, a_path) == a_own;
			if (!is_right) {
				std::printf("%s\n", a_path);
			}
			return is_right;
		});
	};
	CHECK(all(true, { "textures\\actors\\character\\Lydia\\femalebody_1.dds", "actors\\character\\lydia\\body\\femalebody_1.dds",
						"actors\\character\\a\\b\\female\\body.dds", "actors\\character\\body.dds", "Lydia\\female\\body.dds",
						"actors\\character\\snowelffemale\\body.dds", "linked\\head.dds" }));
	CHECK(all(false, { "", "Data/Textures/Actors/Character/Female/FemaleBody_1.dds", "actors\\character\\male\\malehead.dds",
						 "actors\\character\\nordfemale\\femalehead.dds", "actors\\character\\khajiitmale\\khajiitmalehead.dds",
						 "actors\\character\\femaleorc\\a.dds", "actors\\character\\femaleold\\a.dds", "actors\\character\\maleold\\a.dds",
						 "actors\\character\\elf\\female\\a.dds", "actors\\character\\rsv\\old\\orcmale\\a.dds",
						 "actors\\character\\facegendata\\facetint\\a.esp\\1.dds", "actors\\character\\slavetats\\a.dds", "actors\\bear\\a.dds",
						 "armor\\iron\\a.dds", "clothes\\a.dds", "[trx]a\\b.dds", "!ube\\body\\a.dds", "oskin\\fair\\a.dds", "atrium looks\\fair\\a.dds", "linked\\body.dds", "a\\goamear_1.dds", "a\\genitals.dds" }));
}

static void paints_go_to_free_nodes()
{
	const Part body{ Area::body, "a" }, more{ Area::body, "b" }, face{ Area::face, "c" };
	Chosen     chosen;
	chosen.paints = { { &body, 1 }, { &face, 2 }, { &more, 3 } };
	const auto on = [&](Area a_area, std::uint32_t a_node, std::set<std::uint32_t> a_taken) {
		const auto taken = [&](std::uint32_t a_other) { return a_taken.contains(a_other); };
		const auto paint = paint_for(chosen, a_area, a_node, 4, taken);
		return paint ? paint->part->texture : std::string{};
	};
	CHECK(on(Area::body, 3, {}) == "a" && on(Area::body, 2, {}) == "b" && on(Area::body, 1, {}) == "");
	CHECK(on(Area::face, 3, {}) == "c" && on(Area::face, 2, {}) == "" && on(Area::feet, 3, {}) == "");
	// What another mod has put there stays.
	CHECK(on(Area::body, 3, { 3 }) == "" && on(Area::body, 2, { 3 }) == "a" && on(Area::body, 1, { 3 }) == "b");
	CHECK(on(Area::body, 0, { 1, 2, 3 }) == "a" && on(Area::body, 0, { 0, 1, 2, 3 }) == "");
	CHECK(on(Area::body, 4, {}) == "");
}

static void nodes_have_names_as_in_racemenu()
{
	CHECK(node_name(Area::hands, 12) == "Hands [Ovl12]");
	CHECK(node_of("Hands [Ovl12]") == std::pair(Area::hands, 12u) && node_of("Face [Ovl0]") == std::pair(Area::face, 0u));
	for (const auto* other : { "", "Body", "Body [Ovl", "Body [Ovl]", "Body [Ovl1", "Body [Ovl01]", "Body [SOvl1]", "Body [Ovlx]", "Hair [Ovl1]" }) {
		CHECK(!node_of(other));
	}
}

// A fixed rule, and nothing in the list can change it.
static void children_never_get_a_look(const std::string& a_sample)
{
	const auto   list = read(a_sample);
	const Origin adult{ true, 0 }, plain{ true, {} }, unknown{ false, 0 };
	CHECK(look_of(list, false, { adult }) == &list.looks[0]);
	CHECK(!look_of(list, true, { adult }) && !look_of(list, true, { adult, adult }));
	// One who is made from something that is not surely an adult.
	CHECK(!look_of(list, false, { unknown }) && !look_of(list, false, { adult, unknown }));
	CHECK(!look_of(list, false, { unknown, adult }) && !look_of(list, false, {}));
	CHECK(look_of(list, false, { plain, adult }) == &list.looks[0] && !look_of(list, false, { plain }));
	CHECK(is_childish("NordRaceChild") && is_childish("xCHILDx") && !is_childish("NordRace"));
}

static void a_player_who_is_a_child_gets_no_shape(const std::string& a_sample)
{
	auto list = read(a_sample);
	CHECK(shape_of_player(list, false, true, 1.0f, 'f') == &list.shapes[1]);
	CHECK(!shape_of_player(list, true, true, 1.0f, 'f'));
	// A race that no adult has, one that is too small, and a number that is not one.
	CHECK(!shape_of_player(list, false, false, 1.0f, 'f'));
	CHECK(!shape_of_player(list, false, true, 0.86f, 'f') && !shape_of_player(list, false, true, std::nanf(""), 'f'));
	CHECK(!shape_of_player(list, false, true, 1.0f, 'm'));
	list.player.reset();
	CHECK(!shape_of_player(list, false, true, 1.0f, 'f'));
}

static void the_number_of_an_npc_stays()
{
	CHECK(lasting(0x05000A01) == 0xA01 && lasting(0x12000A01) == 0xA01);
	CHECK(lasting(0xFE001812) == 0x812 && lasting(0xFE123812) == 0x812);
}

// The tool rolls with the names as they are in the list, so the same one must win here.
static void only_files_are_named_as_in_the_game()
{
	auto list = read("Atrium looks 3\nshape\tGr\xC3\xB6\xC3\x9F" "er\nslider\tH\xC3\xB6he\t0\t1\nskin\tSch\xC3\xB6n\ntexture\t\xC3\xB6.dds\ttextures\\\xC3\xB6.dds\n"
					 "paint\tM\xC3\xB6we\npart\tbody\ttextures\\m\xC3\xB6we.dds\nplugin\tM\xC3\xB6we.esp\nend\t0\n");
	name_files(list, [](std::string a_text) { return a_text.replace(a_text.find("\xC3\xB6"), 2, "\xF6"); });
	CHECK(list.shapes[0].name == "Gr\xC3\xB6\xC3\x9F" "er" && list.shapes[0].sliders[0].name == "H\xC3\xB6he");
	CHECK(list.skins[0].name == "Sch\xC3\xB6n" && list.skins[0].textures.at("\xF6.dds") == "textures\\\xF6.dds");
	CHECK(list.paints[0].name == "M\xC3\xB6we" && list.paints[0].parts[0].texture == "textures\\m\xF6we.dds");
	CHECK(list.plugins[0].name == "M\xF6we.esp");
}

int main(int a_count, char** a_args)
{
	CHECK(a_count == 2);
	std::ifstream     file{ a_args[1], std::ios::binary };
	std::stringstream sample;
	sample << file.rdbuf();
	reads_what_the_tool_writes(sample.str());
	refuses_what_is_wrong(sample.str());
	chooses_the_same_each_time(sample.str());
	heights_differ_a_little();
	a_height_stays_after_each_loading();
	one_shape_is_a_little_different_for_each();
	names_textures_as_the_list_does();
	a_skin_can_have_steps_of_weight();
	races_of_mods_get_skins();
	a_skin_of_their_own_is_known();
	paints_go_to_free_nodes();
	nodes_have_names_as_in_racemenu();
	children_never_get_a_look(sample.str());
	a_player_who_is_a_child_gets_no_shape(sample.str());
	the_number_of_an_npc_stays();
	only_files_are_named_as_in_the_game();
	std::puts("All tests of the engine passed.");
}
