// What we use of the interface that RaceMenu has for other mods. The order of the functions is
// that of its `IPluginInterface.h`, read on 2026-12-30. It is the same in the source for Skyrim
// 1.6.1170, for 1.7.99, and in RaceMenu 0.5. A function that we do not call only holds its place.
// SPDX-License-Identifier: GPL-3.0-only
// The extra permissions in EXCEPTIONS.md count too, see README.md.
#pragma once

#include <cstdint>

namespace racemenu
{
	class Interface
	{
	public:
		virtual ~Interface() = default;
		virtual std::uint32_t version() = 0;
		virtual void revert() = 0;
	};

	class Map
	{
	public:
		virtual Interface* find(const char* a_name) = 0;
		virtual bool add(const char*, Interface*) = 0;
		virtual Interface* remove(const char*) = 0;
	};

	struct Question
	{
		static constexpr std::uint32_t kType = 0x9E3779B9;

		Map* map = nullptr;
	};

	class Morphs : public Interface
	{
	public:
		virtual void set(RE::TESObjectREFR* a_ref, const char* a_morph, const char* a_key, float a_share) = 0;
		virtual float get(RE::TESObjectREFR* a_ref, const char* a_morph, const char* a_key) = 0;
		virtual void unused02() = 0;
		virtual void unused03() = 0;
		virtual void unused04() = 0;
		virtual void unused05() = 0;
		virtual void unused06() = 0;
		virtual void unused07() = 0;
		virtual void unused08() = 0;
		virtual void unused09() = 0;
		virtual void apply(RE::TESObjectREFR* a_ref, bool a_later) = 0;
		virtual void unused11() = 0;
		virtual void unused12() = 0;
		virtual bool has_any(RE::TESObjectREFR* a_ref) = 0;
		// What the BodyGen files say, by chance.
		virtual std::uint32_t generate(RE::TESObjectREFR* a_ref) = 0;
		virtual void unused15() = 0;
		virtual void unused16() = 0;
		virtual bool has_key(RE::TESObjectREFR* a_ref, const char* a_key) = 0;
		virtual void clear_key(RE::TESObjectREFR* a_ref, const char* a_key) = 0;
	};

	class Overlays : public Interface
	{
	public:
		enum class Kind
		{
			normal,
			spell
		};
		using Installed = void (*)(RE::TESObjectREFR* a_ref, RE::NiAVObject* a_node);

		virtual bool has(RE::TESObjectREFR* a_ref) = 0;
		virtual void add(RE::TESObjectREFR* a_ref, bool a_at_once) = 0;
		virtual void remove(RE::TESObjectREFR* a_ref, bool a_at_once) = 0;
		virtual void unused03() = 0;
		virtual void unused04() = 0;
		virtual void unused05() = 0;
		virtual void unused06() = 0;
		virtual void unused07() = 0;
		// The places are numbered as `atrium::Area`.
		virtual std::uint32_t count(Kind a_kind, std::int32_t a_area) = 0;
		virtual void unused09() = 0;
		virtual bool on_installed(const char* a_key, Installed a_function) = 0;
	};

	class Overrides : public Interface
	{
	public:
		static constexpr std::uint16_t kTexture = 9;

		virtual void unused00() = 0;
		virtual void unused01() = 0;
		virtual void unused02() = 0;
		virtual void unused03() = 0;
		virtual void unused04() = 0;
		virtual void unused05() = 0;
		virtual void unused06() = 0;
		virtual void unused07() = 0;
		virtual void unused08() = 0;
		virtual void unused09() = 0;
		virtual void unused10() = 0;
		virtual void unused11() = 0;
		virtual void unused12() = 0;
		virtual void unused13() = 0;
		virtual bool has(RE::TESObjectREFR* a_ref, bool a_female, const char* a_node, std::uint16_t a_key, std::uint8_t a_index) = 0;
	};

	class Attached
	{
	public:
		virtual void attached(RE::TESObjectREFR* a_ref, RE::TESObjectARMO* a_armor, RE::TESObjectARMA* a_addon,
			RE::NiAVObject* a_object, bool a_first_person, RE::NiNode* a_skeleton, RE::NiNode* a_root) = 0;
	};

	class Updates : public Interface
	{
	public:
		virtual void unused00() = 0;
		virtual void unused01() = 0;
		virtual void unused02() = 0;
		virtual void unused03() = 0;
		virtual void unused04() = 0;
		virtual void unused05() = 0;
		virtual void unused06() = 0;
		virtual void unused07() = 0;
		virtual void tell(Attached* a_who) = 0;
	};
}
