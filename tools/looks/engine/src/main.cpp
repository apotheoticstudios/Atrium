// Gives adult NPCs the shape, the skin and the paints from the list that `atrium-looks` writes.
// SPDX-License-Identifier: GPL-3.0-only
// The extra permissions in EXCEPTIONS.md count too, but not for `loaded`, `shown` and `dress`, see README.md.
#include "RE/Skyrim.h"
#include "SKSE/SKSE.h"

#include "core.h"
#include "racemenu.h"

#include <spdlog/sinks/ostream_sink.h>

#include <array>
#include <cmath>
#include <fstream>
#include <mutex>
#include <ranges>
#include <sstream>
#include <unordered_set>

namespace
{
	using atrium::Area;
	using Slot = RE::BSTextureSet::Texture;
	using Feature = RE::BSShaderMaterial::Feature;

	// Our shapes stand under this name in RaceMenu. When a save loads, it drops those of a plugin that
	// is not there, and there is never one of this name. So no shape stays when this file is gone.
	constexpr auto kKey = "Atrium looks.esp";
	constexpr auto kList = "Data/SKSE/Plugins/AtriumLooks.txt";

	// RaceMenu adds all shapes of an NPC up. These are its own.
	constexpr auto       kOfRaceMenu = "RSMBodyGen";
	// Not shapes, but where XP32 Maximum Skeleton puts weapons and spells.
	constexpr std::array kPlaces{ "RMWQuiver", "RMWBolt", "RMWSword", "RMWSwordLeft", "RMWDagger", "RMWDaggerLeft", "RMWAxe", "RMWAxeLeft",
		"RMWMace", "RMWMaceLeft", "RMWStaff", "RMWStaffLeft", "RMWShield", "RMWBow", "RMWCrossbow", "RMWTwohandedSword", "RMWTwohandedAxe",
		"RMFMagic", "RMFMagicLeft", "RMFShout" };
	// What OBody NG, AutoBody AE and OBody NG Weight leave in a save after they were removed.
	std::vector<const char*> leftovers;

	// Written once, before there is any NPC, and only read from then on. The game loads NPCs in
	// more than one thread.
	atrium::List                                               list;
	std::unordered_set<std::string>                            plugins;
	std::unordered_map<RE::FormID, atrium::Npc> adults;
	std::unordered_set<RE::FormID>                             races;
	std::unordered_map<RE::FormID, atrium::Height>             heights;

	// Who has a skin of their own. Clothes can hide it later, so it stays here until they load again.
	std::mutex                     own_lock;
	std::unordered_set<RE::FormID> own;

	// Who has places for paints from us. RaceMenu writes everybody with places into the save, and makes them
	// again after each loading, with or without us. So this is in the save too, to take only ours away.
	constexpr std::uint32_t        kSaved = 0x41544C4B;  // ATLK
	constexpr std::uint32_t        kPainted = 0x504C4143;  // PLAC
	std::mutex                     painted_lock;
	std::unordered_set<RE::FormID> painted;

	// Who this thread is loading. All parts of the body come after each other then.
	thread_local const RE::TESObjectREFR* loading = nullptr;

	racemenu::Morphs*    morphs = nullptr;
	racemenu::Overlays*  overlays = nullptr;
	racemenu::Overrides* overrides = nullptr;

	// Whether the tool has read all plugins that this record comes from. One that came later could
	// have made a child of an adult.
	bool is_read(const RE::TESForm* a_form)
	{
		const auto files = a_form->sourceFiles.array;
		return files && std::ranges::all_of(*files, [](const auto* a_file) {
			return a_file && plugins.contains(atrium::lower(a_file->GetFilename()));
		});
	}

	atrium::Origin origin(const RE::TESForm* a_form)
	{
		const auto adult = a_form ? adults.find(a_form->GetFormID()) : adults.end();
		if (adult == adults.end()) {
			return { false, {} };
		}
		// The race can come from a template. The limit is for templates that go in a circle.
		for (int i = 0; a_form && i < 32; ++i) {
			if (!is_read(a_form)) {
				return { false, {} };
			}
			const auto npc = a_form->As<RE::TESNPC>();
			a_form = npc ? npc->baseTemplateForm : nullptr;
		}
		return { true, adult->second.look };
	}

	bool is_child(const RE::Actor* a_actor, const RE::TESRace* a_race)
	{
		return a_actor->IsChild() || a_race->IsChildRace() || atrium::is_childish(a_race->GetFormEditorID());
	}

	float weight_of(const RE::TESNPC* a_npc)
	{
		return std::clamp(a_npc->weight / 100.0f, 0.0f, 1.0f);
	}

	// Never for the player.
	atrium::Chosen chosen_for(RE::TESObjectREFR* a_ref)
	{
		const auto actor = a_ref ? a_ref->As<RE::Actor>() : nullptr;
		const auto npc = actor && !actor->IsPlayerRef() ? actor->GetActorBase() : nullptr;
		const auto race = npc ? actor->GetRace() : nullptr;
		if (!race) {
			return {};
		}
		std::vector<atrium::Origin> origins;
		if (!npc->IsDynamicForm()) {
			origins.push_back(origin(npc));
		} else if (const auto leveled = actor->extraList.GetByType<RE::ExtraLeveledCreature>()) {
			// The game has made this one from the NPC that it has drawn and the one in the world.
			origins.push_back(origin(leveled->templateBase));
			origins.push_back(origin(leveled->originalBase));
		} else {
			return {};
		}
		// One who has been turned into something else is not the one that the tool has looked at.
		origins.push_back({ race == npc->race && is_read(race), {} });
		const auto look = atrium::look_of(list, is_child(actor, race), origins);
		if (!look) {
			return {};
		}
		const char sex = npc->GetSex() == RE::SEX::kFemale ? 'f' : 'm';
		const auto known = adults.find(npc->GetFormID());
		const auto person = known != adults.end() ? known->second.person : std::nullopt;
		auto       chosen = atrium::choose(list, *look, sex, person.value_or(atrium::lasting(actor->GetFormID())));
		chosen.weight = weight_of(npc);
		if (const std::scoped_lock lock{ own_lock }; own.contains(actor->GetFormID())) {
			chosen.skin = nullptr;
		}
		return chosen;
	}

	// Where a material has a texture loaded, if this kind has one for the slot.
	RE::NiPointer<RE::NiSourceTexture>* loaded(RE::BSLightingShaderMaterialBase* a_material, std::uint32_t a_slot)
	{
		switch (a_slot) {
		case Slot::kDiffuse:
			return &a_material->diffuseTexture;
		case Slot::kNormal:
			return &a_material->normalTexture;
		case Slot::kSpecular:
			return &a_material->specularBackLightingTexture;
		default:
			break;
		}
		if (a_material->GetFeature() != Feature::kFaceGen) {
			return nullptr;
		}
		const auto face = static_cast<RE::BSLightingShaderMaterialFacegen*>(a_material);
		switch (a_slot) {
		case Slot::kSubsurfaceTint:
			return &face->subsurfaceTexture;
		case Slot::kDetailMap:
			return &face->detailTexture;
		case Slot::kMultilayer:
			return &face->tintTexture;
		default:
			return nullptr;
		}
	}

	// The texture that is seen. A face has those of its head part, and still names those of its mesh.
	std::string shown(RE::BSLightingShaderMaterialBase* a_material, std::uint32_t a_slot)
	{
		const char* const named = a_material->textureSet->GetTexturePath(static_cast<Slot>(a_slot));
		if (!named || !*named) {
			return {};
		}
		const auto  texture = loaded(a_material, a_slot);
		const char* name = texture && *texture ? (*texture)->name.c_str() : nullptr;
		// What the game takes for a missing file has a name without an ending.
		if (!name || !atrium::lower(name).ends_with(".dds")) {
			name = named;
		}
		return "textures\\" + atrium::below_textures(name);
	}

	// Changed from `SwapMaterial` in OSkin NG 1.3.0, GPL-3.0, which comes from Papyrus Extender by powerof3, MIT then.
	// shortcut: new textures are read at once, which can be felt when many NPCs come with large ones;
	// if a test shows that, load them before in the background as OSkin NG does.
	void dress(RE::BSGeometry* a_part, const atrium::Chosen& a_chosen, const atrium::Chosen::Painted* a_paint)
	{
		const auto property = netimmerse_cast<RE::BSLightingShaderProperty*>(a_part->GetGeometryRuntimeData().shaderProperty.get());
		const auto old = property ? static_cast<RE::BSLightingShaderMaterialBase*>(property->material) : nullptr;
		if (!old || !old->textureSet) {
			return;
		}
		const auto feature = old->GetFeature();
		const bool is_skin = feature == Feature::kFaceGen || feature == Feature::kFaceGenRGBTint;
		if (!is_skin && !a_paint) {
			return;
		}

		std::array<std::string, Slot::kTotal> paths;
		std::array<bool, Slot::kTotal>        is_new{};
		for (std::uint32_t slot = 0; slot < Slot::kTotal; ++slot) {
			paths[slot] = shown(old, slot);
			if (a_chosen.skin) {
				if (const auto file = atrium::file_for(*a_chosen.skin, atrium::place_of(paths[slot]), a_chosen.weight)) {
					paths[slot] = *file;
					is_new[slot] = true;
				}
			}
		}
		if (a_paint) {
			paths[Slot::kDiffuse] = a_paint->part->texture;
			is_new[Slot::kDiffuse] = true;
		}
		if (std::ranges::none_of(is_new, std::identity{})) {
			return;
		}

		const RE::NiPointer<RE::BSShaderTextureSet> textures{ RE::BSShaderTextureSet::Create() };
		// Only this kind of material has a color. RaceMenu turns its nodes into it in the same way.
		const auto color = a_paint ? a_paint->color : std::nullopt;
		const bool is_turned = color && feature != Feature::kFaceGenRGBTint;
		RE::BSLightingShaderMaterialBase* material = nullptr;
		if (is_turned) {
			material = RE::BSLightingShaderMaterialBase::CreateMaterial<RE::BSLightingShaderMaterialFacegenTint>();
		} else {
			material = static_cast<RE::BSLightingShaderMaterialBase*>(old->Create());
		}
		if (!material || !textures) {
			return;
		}
		for (std::uint32_t slot = 0; slot < Slot::kTotal; ++slot) {
			if (!paths[slot].empty()) {
				textures->SetTexturePath(static_cast<Slot>(slot), paths[slot].c_str());
			}
		}
		if (is_turned) {
			material->CopyBaseMembers(old);
			property->SetFlags(RE::BSShaderProperty::EShaderPropertyFlag8::kFace, false);
			property->SetFlags(RE::BSShaderProperty::EShaderPropertyFlag8::kFaceGenRGBTint, true);
		} else {
			material->CopyMembers(old);
		}
		material->ClearTextures();
		material->OnLoadTextureSet(0, textures.get());
		// Some are not named, as the tint of a face, and would be lost.
		for (std::uint32_t slot = 0; slot < Slot::kTotal; ++slot) {
			const auto from = loaded(old, slot);
			const auto to = loaded(material, slot);
			if (!is_new[slot] && from && *from && to) {
				*to = *from;
			}
		}
		if (a_paint) {
			material->materialAlpha = 1.0f;
		}
		if (color) {
			static_cast<RE::BSLightingShaderMaterialFacegenTint*>(material)->tintColor = RE::NiColor{ *color };
		}
		property->SetMaterial(material, true);
		property->SetupGeometry(a_part);
		property->FinishSetupGeometry(a_part);
		// `SetMaterial` has made its own copy.
		material->~BSLightingShaderMaterialBase();
		if (is_turned) {
			RE::MemoryManager::GetSingleton()->GetThreadScrapHeap()->Deallocate(material);
		} else {
			RE::free(material);
		}
	}

	// The texture that shows that this NPC has a skin of their own, or nothing. As in OSkin NG, only
	// the face counts of the head, and no paints.
	std::string own_skin(RE::BSGeometry* a_part, const atrium::Skin& a_skin, std::string_view a_face)
	{
		const auto property = netimmerse_cast<RE::BSLightingShaderProperty*>(a_part->GetGeometryRuntimeData().shaderProperty.get());
		const auto material = property ? static_cast<RE::BSLightingShaderMaterialBase*>(property->material) : nullptr;
		if (!material || !material->textureSet) {
			return {};
		}
		const auto name = atrium::lower(a_part->name.c_str());
		const bool is_face = material->GetFeature() == Feature::kFaceGen && (a_face.empty() || name == a_face);
		const bool is_body = material->GetFeature() == Feature::kFaceGenRGBTint;
		if ((!is_face && !is_body) || name.contains("mouth") || name.contains("ovl")) {
			return {};
		}
		for (const auto slot : { Slot::kDiffuse, Slot::kNormal, Slot::kSubsurfaceTint, Slot::kDetailMap, Slot::kSpecular }) {
			if (auto path = shown(material, slot); atrium::is_own_skin(a_skin, path)) {
				return path;
			}
		}
		return {};
	}

	// shortcut: if clothes hide a skin of their own while an NPC loads, and the face has that of the
	// game, the other parts keep the pack until the NPC loads again.
	void dress_all(RE::TESObjectREFR* a_ref, RE::NiAVObject* a_from)
	{
		if (!a_from || !a_ref || a_ref == loading) {
			return;
		}
		const auto chosen = chosen_for(a_ref);
		if (!chosen.skin) {
			return;
		}
		const auto  part = a_ref->As<RE::Actor>()->GetActorBase()->GetCurrentHeadPartByType(RE::BGSHeadPart::HeadPartType::kFace);
		const auto  face = part ? atrium::lower(part->formEditorID.c_str()) : std::string{};
		std::string found;
		RE::BSVisit::TraverseScenegraphGeometries(a_from, [&](RE::BSGeometry* a_part) {
			found = own_skin(a_part, *chosen.skin, face);
			return found.empty() ? RE::BSVisit::BSVisitControl::kContinue : RE::BSVisit::BSVisitControl::kStop;
		});
		if (!found.empty()) {
			SKSE::log::info("{:08X} keeps the skin of their own, {}", a_ref->GetFormID(), found);
			const std::scoped_lock lock{ own_lock };
			own.insert(a_ref->GetFormID());
			return;
		}
		RE::BSVisit::TraverseScenegraphGeometries(a_from, [&](RE::BSGeometry* a_part) {
			dress(a_part, chosen, nullptr);
			return RE::BSVisit::BSVisitControl::kContinue;
		});
	}

	// RaceMenu keeps these and uses them for each part of the body that comes. Tells whether the
	// shape can be another one now.
	bool prepare(RE::Actor* a_actor, const atrium::Chosen& a_chosen)
	{
		bool       had = false;
		const auto clear = [&](const char* a_key) {
			if (morphs->has_key(a_actor, a_key)) {
				morphs->clear_key(a_actor, a_key);
				had = true;
			}
		};
		clear(kKey);
		std::ranges::for_each(leftovers, clear);
		if (a_chosen.shape) {
			// RaceMenu does this only for who has no morphs yet, and would find ours.
			if (!morphs->has_any(a_actor)) {
				morphs->generate(a_actor);
			}
			std::array<float, kPlaces.size()> places{};
			std::ranges::transform(kPlaces, places.begin(), [&](const char* a_name) { return morphs->get(a_actor, a_name, kOfRaceMenu); });
			clear(kOfRaceMenu);
			for (std::size_t at = 0; at < places.size(); ++at) {
				if (places[at] != 0.0f) {
					morphs->set(a_actor, kPlaces[at], kOfRaceMenu, places[at]);
				}
			}
			for (const auto& slider : a_chosen.shape->sliders) {
				morphs->set(a_actor, slider.name.c_str(), kKey, std::lerp(slider.slim, slider.heavy, a_chosen.weight));
			}
		}
		return had || a_chosen.shape;
	}

	// Whether the player or another mod has put a paint on this node.
	bool is_taken(RE::TESObjectREFR* a_ref, Area a_area, std::uint32_t a_node)
	{
		const bool female = a_ref->As<RE::Actor>()->GetActorBase()->GetSex() == RE::SEX::kFemale;
		return overrides->has(a_ref, female, atrium::node_name(a_area, a_node).c_str(), racemenu::Overrides::kTexture, 0);
	}

	std::uint32_t nodes_of(Area a_area)
	{
		return overlays->count(racemenu::Overlays::Kind::normal, static_cast<std::int32_t>(a_area));
	}

	// Gives places for paints, and takes ours away from whoever has no paint any more: each one is drawn, also
	// an empty one.
	void set_places(RE::Actor* a_actor, const atrium::Chosen& a_chosen)
	{
		const auto             id = a_actor->GetFormID();
		const std::scoped_lock lock{ painted_lock };
		if (!a_chosen.paints.empty()) {
			// Only with a body. RaceMenu does this a little later, and stops the game if it finds an NPC that
			// the game is still putting together (0.5 beta, SKSE64Plugins, pull request 90).
			if (a_actor->Is3DLoaded() && !overlays->has(a_actor)) {
				overlays->add(a_actor, false);
				painted.insert(id);
			}
			return;
		}
		const auto has_other = [&](Area a_area) {
			const auto nodes = std::views::iota(0u, nodes_of(a_area));
			return std::ranges::any_of(nodes, [&](std::uint32_t a_node) { return is_taken(a_actor, a_area, a_node); });
		};
		if (painted.contains(id) && std::ranges::none_of(std::array{ Area::body, Area::hands, Area::feet, Area::face }, has_other)) {
			painted.erase(id);
			SKSE::log::info("{:08X} has no paint any more, and loses the places for them.", id);
			SKSE::GetTaskInterface()->AddTask([id] {
				// At once: if RaceMenu does it later, it takes them off its list first and then finds nothing to do.
				if (const auto actor = RE::TESForm::LookupByID<RE::Actor>(id)) {
					overlays->remove(actor, true);
				}
			});
		}
	}

	// RaceMenu has made or renewed one of its nodes for paints. Nothing of this gets into a save.
	void on_paint_node(RE::TESObjectREFR* a_ref, RE::NiAVObject* a_node)
	{
		const auto part = a_node ? a_node->AsGeometry() : nullptr;
		if (!part) {
			return;
		}
		const auto                     chosen = chosen_for(a_ref);
		const atrium::Chosen::Painted* paint = nullptr;
		const auto                     node = atrium::node_of(a_node->name.c_str());
		if (node && !chosen.paints.empty()) {
			const auto [area, number] = *node;
			paint = atrium::paint_for(chosen, area, number, nodes_of(area), [&](std::uint32_t a_other) { return is_taken(a_ref, area, a_other); });
		}
		if (paint) {
			SKSE::log::info("{:08X}: {} shows {}", a_ref->GetFormID(), a_node->name.c_str(), paint->part->texture);
		}
		dress(part, chosen, paint);
	}

	void tell(const RE::Actor* a_actor, const atrium::Chosen& a_chosen)
	{
		std::string what;
		if (a_chosen.shape) {
			what += " shape \"" + a_chosen.shape->name + '"';
		}
		if (a_chosen.skin) {
			what += " skin \"" + a_chosen.skin->name + '"';
		}
		for (const auto& paint : a_chosen.paints) {
			what += " paint " + paint.part->texture;
		}
		SKSE::log::info("{} {:08X}:{}", a_actor->GetName(), a_actor->GetFormID(), what.empty() ? " nothing" : what);
	}

	// RaceMenu keeps the shape from then on, and adds the sliders that the player sets in its menu.
	// Without a preset from the user nothing is changed, only what we gave before is taken away.
	void shape_player()
	{
		const auto player = RE::PlayerCharacter::GetSingleton();
		const auto npc = player ? player->GetActorBase() : nullptr;
		const auto race = npc ? player->GetRace() : nullptr;
		if (!race) {
			return;
		}
		bool changed = false;
		if (list.player) {
			const bool     female = npc->GetSex() == RE::SEX::kFemale;
			const bool     known = races.contains(race->GetFormID()) && is_read(race);
			const float    height = race->data.height[female ? RE::SEX::kFemale : RE::SEX::kMale] * npc->height;
			atrium::Chosen chosen;
			chosen.shape = atrium::shape_of_player(list, is_child(player, race), known, height, female ? 'f' : 'm');
			chosen.weight = weight_of(npc);
			changed = prepare(player, chosen);
			tell(player, chosen);
		} else if (morphs->has_key(player, kKey)) {
			morphs->clear_key(player, kKey);
			changed = true;
		}
		if (changed && player->Is3DLoaded()) {
			morphs->apply(player, true);
		}
	}

	// The player can be somebody else after the menu that makes characters, and after each change of
	// the race, as that of a vampire or a werewolf.
	struct OnPlayer : RE::BSTEventSink<RE::MenuOpenCloseEvent>, RE::BSTEventSink<RE::TESSwitchRaceCompleteEvent>
	{
		RE::BSEventNotifyControl ProcessEvent(const RE::MenuOpenCloseEvent* a_event, RE::BSTEventSource<RE::MenuOpenCloseEvent>*) override
		{
			if (a_event && !a_event->opening && a_event->menuName == RE::RaceSexMenu::MENU_NAME) {
				shape_player();
			}
			return RE::BSEventNotifyControl::kContinue;
		}

		RE::BSEventNotifyControl ProcessEvent(const RE::TESSwitchRaceCompleteEvent* a_event, RE::BSTEventSource<RE::TESSwitchRaceCompleteEvent>*) override
		{
			if (a_event && a_event->subject && a_event->subject->IsPlayerRef()) {
				shape_player();
			}
			return RE::BSEventNotifyControl::kContinue;
		}
	};

	struct OnLoaded : RE::BSTEventSink<RE::TESObjectLoadedEvent>
	{
		RE::BSEventNotifyControl ProcessEvent(const RE::TESObjectLoadedEvent* a_event, RE::BSTEventSource<RE::TESObjectLoadedEvent>*) override
		{
			if (const auto actor = a_event && a_event->loaded ? RE::TESForm::LookupByID<RE::Actor>(a_event->formID) : nullptr) {
				set_places(actor, chosen_for(actor));
			}
			return RE::BSEventNotifyControl::kContinue;
		}
	};

	// Whose height somebody has: their own, or that of whom they take it from. Nobody if a list draws that one.
	const RE::TESNPC* source_of_height(const RE::TESForm* a_form)
	{
		// The limit is for templates that go in a circle.
		for (int i = 0; a_form && i < 32; ++i) {
			const auto npc = a_form->As<RE::TESNPC>();
			if (!npc || !npc->baseTemplateForm || !npc->actorData.templateUseFlags.all(RE::ACTOR_BASE_DATA::TEMPLATE_USE_FLAG::kTraits)) {
				return npc;
			}
			a_form = npc->baseTemplateForm;
		}
		return nullptr;
	}

	// When a save is loaded while another one is played, the game makes some records anew from the plugins.
	void keep_height(RE::Actor* a_actor, RE::TESNPC* a_npc)
	{
		const RE::TESNPC* source = a_npc;
		if (a_npc->IsDynamicForm()) {
			const auto leveled = a_actor->extraList.GetByType<RE::ExtraLeveledCreature>();
			source = leveled ? source_of_height(leveled->originalBase) : nullptr;
			if (leveled && !source) {
				source = source_of_height(leveled->templateBase);
			}
		}
		const auto height = source ? heights.find(source->GetFormID()) : heights.end();
		if (height == heights.end()) {
			return;
		}
		if (const auto kept = height->second.kept(a_npc->height); kept != a_npc->height) {
			SKSE::log::info("{:08X} had the height of the plugins again.", a_actor->GetFormID());
			a_npc->height = kept;
		}
	}

	struct Load3D
	{
		static RE::NiAVObject* thunk(RE::Character* a_this, bool a_in_background)
		{
			{
				const std::scoped_lock lock{ own_lock };
				own.erase(a_this->GetFormID());
			}
			if (const auto npc = a_this->GetActorBase()) {
				keep_height(a_this, npc);
				const auto chosen = chosen_for(a_this);
				prepare(a_this, chosen);
				tell(a_this, chosen);
			}
			const auto before = std::exchange(loading, a_this);
			const auto root = func(a_this, a_in_background);
			loading = before;
			dress_all(a_this, root);
			return root;
		}
		static inline REL::Relocation<decltype(thunk)> func;
	};

	// The head can come after the body.
	struct FixSkinInstances
	{
		static void thunk(RE::BSFaceGenNiNode* a_this, RE::NiNode* a_skeleton, bool a_arg2)
		{
			func(a_this, a_skeleton, a_arg2);
			if (a_skeleton) {
				dress_all(a_this->GetUserData(), a_this);
			}
		}
		static inline REL::Relocation<decltype(thunk)> func;
	};

	// Clothes can bring skin with them, and the body comes back without them.
	class OnAttached final : public racemenu::Attached
	{
		void attached(RE::TESObjectREFR* a_ref, RE::TESObjectARMO*, RE::TESObjectARMA*, RE::NiAVObject* a_object, bool, RE::NiNode*, RE::NiNode*) override
		{
			dress_all(a_ref, a_object);
		}
	};

	// Scripts can have the game set the first textures again.
	class OnUpdate final : public RE::BSTEventSink<SKSE::NiNodeUpdateEvent>
	{
		RE::BSEventNotifyControl ProcessEvent(const SKSE::NiNodeUpdateEvent* a_event, RE::BSTEventSource<SKSE::NiNodeUpdateEvent>*) override
		{
			if (const auto ref = a_event ? a_event->reference : nullptr) {
				dress_all(ref, ref->Get3D(false));
			}
			return RE::BSEventNotifyControl::kContinue;
		}
	};

	// The list is in UTF-8, and the game names files in the code page of Windows.
	std::string for_the_game(const std::string& a_text)
	{
		const auto wide = SKSE::stl::utf8_to_utf16(a_text).value_or(L"");
		const auto to = [&](char* a_to, int a_size) {
			return REX::W32::WideCharToMultiByte(0, 0, wide.data(), static_cast<int>(wide.size()), a_to, a_size, nullptr, nullptr);
		};
		std::string text(to(nullptr, 0), '\0');
		to(text.data(), static_cast<int>(text.size()));
		return text;
	}

	void read_list()
	{
		std::ifstream file{ kList, std::ios::binary };
		if (!file) {
			throw std::runtime_error("there is no list");
		}
		std::ostringstream text;
		text << file.rdbuf();
		std::istringstream lines{ for_the_game(text.str()) };
		list = atrium::Reader::read(lines);

		// These do the same work, and doing it twice adds up.
		const bool shapes_of_others = REX::W32::GetModuleHandleW(L"OBody.dll") || REX::W32::GetModuleHandleW(L"autoBodyAE.dll");
		if (shapes_of_others) {
			SKSE::log::info("OBody NG or AutoBody AE is there, so the shapes are left to it.");
			std::ranges::for_each(list.looks, [](auto& a_look) { a_look.shapes.clear(); });
			list.player.reset();
		} else {
			leftovers = { "OBody", "OClothe", "autoBody", "autoBodyClothes" };
		}
		if (!REX::W32::GetModuleHandleW(L"OBodyNGWeight.dll")) {
			leftovers.insert(leftovers.end(), { "OBW", "OBWClo" });
		}
		if (REX::W32::GetModuleHandleW(L"OSkin.dll")) {
			SKSE::log::info("OSkin NG is there, so the skins are left to it.");
			std::ranges::for_each(list.looks, [](auto& a_look) { a_look.skins.clear(); });
		}

		// The source of RaceMenu 0.5 stops the game there at any paint (SKSE64Plugins, pull request 88).
		// shortcut: for each 1.7, until a version of RaceMenu with the repair is out.
		if (REL::Module::get().version() >= REL::Version{ 1, 7 }) {
			SKSE::log::info("Skyrim 1.7 gets no tattoos yet, since RaceMenu can stop the game there.");
			std::ranges::for_each(list.looks, [](auto& a_look) { a_look.paints.clear(); });
		}

		// A skin or paint that has been removed since then must not leave an NPC without a texture.
		std::unordered_map<std::string, bool> files;
		std::size_t                           gone = 0;
		const auto                            is_gone = [&](const std::string& a_path) {
            const auto [at, is_first] = files.try_emplace(a_path);
            if (is_first) {
                at->second = !RE::BSResourceNiBinaryStream{ a_path }.good();
                gone += at->second;
            }
            return at->second;
		};
		for (auto& skin : list.skins) {
			std::erase_if(skin.textures, [&](const auto& a_texture) { return is_gone(a_texture.second); });
		}
		for (auto& paint : list.paints) {
			std::erase_if(paint.parts, [&](const auto& a_part) { return is_gone(a_part.texture); });
		}
		if (gone) {
			SKSE::log::warn("{} textures of the list are not there any more. Save the looks again.", gone);
		}

		const auto data = RE::TESDataHandler::GetSingleton();
		std::size_t looks = 0;
		for (const auto& plugin : list.plugins) {
			plugins.insert(atrium::lower(plugin.name));
			for (const auto& npc : plugin.npcs) {
				if (const auto form = data->LookupForm<RE::TESNPC>(npc.id, plugin.name)) {
					adults.emplace(form->GetFormID(), npc);
					looks += npc.look.has_value();
				}
			}
			for (const auto id : plugin.races) {
				if (const auto race = data->LookupForm<RE::TESRace>(id, plugin.name)) {
					races.insert(race->GetFormID());
				}
			}
		}
		for (const auto* plugin : data->files) {
			if (plugin && plugin->GetCompileIndex() != 0xFF && !plugins.contains(atrium::lower(plugin->GetFilename()))) {
				SKSE::log::warn("{} is not in the list, so NPCs that it changes get nothing. Save the looks again.", plugin->GetFilename());
			}
		}
		SKSE::log::info("{} adults are known, and {} of them have a look.", adults.size(), looks);
	}

	// The game never puts this into a save, so it is as in the plugins without this file. Whoever the
	// game makes from an NPC gets the height of that one.
	void set_heights()
	{
		for (const auto& [id, adult] : adults) {
			const auto npc = RE::TESForm::LookupByID<RE::TESNPC>(id);
			const auto race = npc ? npc->race : nullptr;
			if (!race) {
				continue;
			}
			const bool is_child = race->IsChildRace() || atrium::is_childish(race->GetFormEditorID());
			if (const auto look = atrium::look_of(list, is_child, { origin(npc), { is_read(race), {} } })) {
				const atrium::Height height{ npc->height, npc->height * atrium::height_of(*look, adult.person.value_or(atrium::lasting(id))) };
				if (height.ours != height.before) {
					npc->height = height.ours;
					heights.emplace(id, height);
				}
			}
		}
		if (!heights.empty()) {
			SKSE::log::info("{} adults are smaller or taller.", heights.size());
		}
	}

	void start()
	{
		racemenu::Question question;
		SKSE::GetMessagingInterface()->Dispatch(racemenu::Question::kType, &question, sizeof(&question), "skee");
		if (!question.map) {
			throw std::runtime_error("RaceMenu is not there");
		}
		morphs = static_cast<racemenu::Morphs*>(question.map->find("BodyMorph"));
		overlays = static_cast<racemenu::Overlays*>(question.map->find("Overlay"));
		overrides = static_cast<racemenu::Overrides*>(question.map->find("Override"));
		const auto updates = static_cast<racemenu::Updates*>(question.map->find("ActorUpdateManager"));
		if (!morphs || morphs->version() < 4 || !overlays || overlays->version() < 2 || !overrides || overrides->version() < 2 || !updates) {
			throw std::runtime_error("this RaceMenu is too old");
		}
		read_list();
		set_heights();

		static OnAttached on_attached;
		updates->tell(&on_attached);
		overlays->on_installed(kKey, on_paint_node);
		static OnUpdate on_update;
		if (const auto source = SKSE::GetNiNodeUpdateEventSource()) {
			source->AddEventSink(&on_update);
		}
		static OnLoaded on_loaded;
		RE::ScriptEventSourceHolder::GetSingleton()->AddEventSink<RE::TESObjectLoadedEvent>(&on_loaded);
		static OnPlayer on_player;
		RE::UI::GetSingleton()->AddEventSink<RE::MenuOpenCloseEvent>(&on_player);
		RE::ScriptEventSourceHolder::GetSingleton()->AddEventSink<RE::TESSwitchRaceCompleteEvent>(&on_player);
		REL::Relocation<std::uintptr_t> character{ RE::VTABLE_Character[0] };
		Load3D::func = character.write_vfunc(0x6A, Load3D::thunk);
		REL::Relocation<std::uintptr_t> face{ RE::VTABLE_BSFaceGenNiNode[0] };
		FixSkinInstances::func = face.write_vfunc(0x3E, FixSkinInstances::thunk);
	}

	// A save brings back the shapes from the time when it was made.
	void after_loading()
	{
		RE::ProcessLists::GetSingleton()->ForAllActors([](RE::Actor* a_actor) {
			if (!a_actor->IsPlayerRef() && a_actor->GetActorBase() && a_actor->Is3DLoaded()) {
				const auto chosen = chosen_for(a_actor);
				if (prepare(a_actor, chosen)) {
					morphs->apply(a_actor, true);
				}
				set_places(a_actor, chosen);
				dress_all(a_actor, a_actor->Get3D(false));
			}
			return RE::BSContainer::ForEachResult::kContinue;
		});
		// Also those who are somewhere else. Whoever the game does not know now has their turn when they come.
		const auto all = [] {
			const std::scoped_lock lock{ painted_lock };
			return painted;
		}();
		for (const auto id : all) {
			if (const auto actor = RE::TESForm::LookupByID<RE::Actor>(id); actor && actor->GetActorBase()) {
				set_places(actor, chosen_for(actor));
			}
		}
		shape_player();
	}

	void write_painted(SKSE::SerializationInterface* a_save)
	{
		const std::scoped_lock lock{ painted_lock };
		if (!painted.empty() && a_save->OpenRecord(kPainted, 1)) {
			for (const auto id : painted) {
				a_save->WriteRecordData(id);
			}
		}
	}

	void read_painted(SKSE::SerializationInterface* a_save)
	{
		const std::scoped_lock lock{ painted_lock };
		std::uint32_t          type = 0, version = 0, size = 0;
		while (a_save->GetNextRecordInfo(type, version, size)) {
			RE::FormID saved = 0;
			while (type == kPainted && a_save->ReadRecordData(saved) == sizeof(saved)) {
				// The plugins can be in another order since then.
				if (RE::FormID id = 0; a_save->ResolveFormID(saved, id)) {
					painted.insert(id);
				}
			}
		}
	}

	// The library would open the log in a function that must not fail. A folder that nobody may write into, or a user
	// name with letters that the code page of this Windows lacks, would then end Skyrim at each start.
	void open_log()
	{
		// Other threads can still write while the game ends, so nobody closes it.
		static auto& file = *new std::ofstream;
		try {
			if (const auto folder = SKSE::log::log_directory()) {
				file.open(*folder / "AtriumLooks.log", std::ios::trunc);
				spdlog::set_default_logger(std::make_shared<spdlog::logger>("global", std::make_shared<spdlog::sinks::ostream_sink_mt>(file, true)));
				// `atrium-looks played` reads what comes after the three brackets.
				spdlog::set_pattern("[%T.%e] [%=5t] [%L] %v");
				SKSE::log::info("{} v{}", SKSE::GetPluginName(), SKSE::GetPluginVersion());
			}
		} catch (const std::exception&) {
			// Then there is no log.
		}
	}

	void on_message(SKSE::MessagingInterface::Message* a_message)
	{
		if (a_message->type == SKSE::MessagingInterface::kDataLoaded) {
			try {
				start();
			} catch (const std::exception& error) {
				adults.clear();
				morphs = nullptr;
				SKSE::log::error("Nobody gets anything: {}.", error.what());
			}
		} else if (a_message->type == SKSE::MessagingInterface::kPostLoadGame && morphs) {
			after_loading();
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
	const auto save = SKSE::GetSerializationInterface();
	save->SetUniqueID(kSaved);
	save->SetSaveCallback(write_painted);
	save->SetLoadCallback(read_painted);
	save->SetRevertCallback([](SKSE::SerializationInterface*) {
		const std::scoped_lock lock{ painted_lock };
		painted.clear();
	});
	return SKSE::GetMessagingInterface()->RegisterListener(on_message);
}
