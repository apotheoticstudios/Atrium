"""world.py <library folder> <bridge> <mesh> [large]: a made-up game with about 300 people and a deployed library.
`large` makes it as big as a long mod list: 8,000 people, 1,500 clothes and 300 mods with settings.

`bridge` is the example of that name of Atrium's crate `storage`, `mesh` is made from mesh.rs. Nothing here
comes from Skyrim or from a mod."""
import contextlib, itertools, json, math, pathlib, random, sqlite3, struct, subprocess, sys, tempfile
sys.dont_write_bytecode = True
import bodies, menus
from bodies import SHAPE, TOOL

lib, BRIDGE, MESH = pathlib.Path(sys.argv[1]), sys.argv[2], sys.argv[3]
LARGE = 'large' in sys.argv[4:]
data = lib / 'test-data'
data.mkdir(parents=True)
random.seed(3)


# Plugins
def field(kind, content): return kind.encode() + struct.pack('<H', len(content)) + content
def text(kind, content): return field(kind, content.encode() + b'\0')
def link(kind, form): return field(kind, struct.pack('<I', form))


def record(kind, form, *fields):
    body = b''.join(fields)
    return kind, kind.encode() + struct.pack('<IIIIHH', len(body), 0, form, 0, 44, 0) + body


def plugin(flags, masters, records):
    head = field('HEDR', bytes(12)) + b''.join(text('MAST', m) + field('DATA', bytes(8)) for m in masters)
    out, kinds = b'TES4' + struct.pack('<IIIIHH', len(head), flags, 0, 0, 44, 0) + head, {}
    for kind, content in records:
        kinds.setdefault(kind, []).append(content)
    for kind, contents in kinds.items():
        body = b''.join(contents)
        out += b'GRUP' + struct.pack('<I', len(body) + 24) + kind.encode() + bytes(12) + body
    return out


def around(label, kind, inside): return b'GRUP' + struct.pack('<IIIQ', len(inside) + 24, label, kind, 0) + inside


BODY, HANDS, FEET, HEAD, CLOAK = 4, 8, 128, 2, 1 << 16
LIGHT, HEAVY, CLOTH = 0, 1, 2
RICH, POOR = 0x7F0, 0x7F1
# What shops for armor and for clothes deal in.
SMITH, TAILOR = 0x7F2, 0x7F3
mesh = lambda name: name.title().replace(' ', '').replace('-', '')


def wear(own, items):
    """Records for clothes, each with an outfit of its own: name, slot, weight, rating, price, keyword, only for women."""
    out = []
    for n, (name, slot, weight, rating, price, keyword, women) in enumerate(items):
        item, addon, id = own | 0x800 + n, own | 0xA00 + n, mesh(name)
        out.append(record('ARMA', addon, link('RNAM', 0x801), text('MOD3', f'{id}f.nif'), *([] if women else [text('MOD2', f'{id}.nif')])))
        out.append(record('ARMO', item, text('EDID', id), text('FULL', name), field('BOD2', struct.pack('<II', slot, weight)), link('MODL', addon),
                          field('DATA', struct.pack('<If', price, 1)), field('DNAM', struct.pack('<I', rating)), field('KWDA', struct.pack('<II', TAILOR if weight == CLOTH else SMITH, keyword or 0x800))))
        out.append(record('OTFT', own | 0xE00 + n, text('EDID', id + 'Outfit'), link('INAM', item)))
    return out


GAME = [('Fine Clothes', BODY, CLOTH, 0, 90, RICH, 0), ('Farm Clothes', BODY, CLOTH, 0, 3, POOR, 0), ('Mage Robes', BODY, CLOTH, 0, 60, 0, 0),
        ('Iron Armor', BODY, HEAVY, 2500, 125, 0, 0), ('Hide Armor', BODY, LIGHT, 2000, 50, 0, 0), ('Guard Armor', BODY, LIGHT, 2300, 75, 0, 0)]
PEOPLE = [('JobJarlFaction', 'Jarl', 9, 'Fine Clothes', 1), ('JobHousecarlFaction', 'Housecarl', 9, 'Iron Armor', 1), ('JobInnkeeperFaction', 'Innkeeper', 15, 'Farm Clothes', 1),
          ('CollegeofWinterholdFaction', 'College Mage', 14, 'Mage Robes', 1), ('GuardDialogueFaction', 'Whiterun Guard', 90, 'Guard Armor', 0),
          ('BanditFaction', 'Bandit', 90, 'Hide Armor', 0), ('JobFarmerFaction', 'Farmer', 40, 'Farm Clothes', 1), ('DockFaction', 'Argonian', 12, 'Farm Clothes', 1),
          ('BanditFaction', 'Bandit Chief', 6, 'Hide Armor', 0)]
# Of those with farm clothes every second couple lives in the second one, and everybody else in the first.
TOWNS = {0x2100: 'CrimeFactionWhiterun', 0x2101: 'CrimeFactionRift'}
SHOPS = [('Smith', [SMITH]), ('Tailor', [TAILOR]), ('Trader', [SMITH, TAILOR])]
RACES = {'Child': 0x802, 'Argonian': 0x803}
if LARGE:
    PEOPLE = [(faction, name, count * 20, *rest) for faction, name, count, *rest in PEOPLE]
    PEOPLE += [(f'Village{n}Faction', f'Villager of the {n}. Village', 30, 'Farm Clothes', 1) for n in range(90)]


def game():
    race = bytearray(128)
    race[16:24] = struct.pack('<ff', 1, 1)
    child = bytearray(race)
    child[32] = 4
    out = [record('KYWD', form, text('EDID', name)) for form, name in ((0x800, 'ActorTypeNPC'), (RICH, 'ClothingRich'), (POOR, 'ClothingPoor'),
                                                                                      (SMITH, 'VendorItemArmor'), (TAILOR, 'VendorItemClothing'))]
    out += [record('RACE', form, text('EDID', name), text('FULL', shown), field('DATA', bytes(kind)), link('KWDA', 0x800))
            for form, name, shown, kind in ((0x801, 'NordRace', 'Nord', race), (0x802, 'NordRaceChild', 'Nord', child), (0x803, 'ArgonianRace', 'Argonian', race),
                                             (0x804, 'OrcRace', 'Orc', race), (0x805, 'HighElfRace', 'High Elf', race), (0x806, 'ElderRace', 'Elder', race))]
    out += wear(0x1000, GAME)
    form, wears = 0x3000, {name: 0x1E00 + n for n, (name, *_) in enumerate(GAME)}
    out += [record('FACT', town, text('EDID', name)) for town, name in TOWNS.items()]
    # Housecarls can follow the player, as in the game.
    out.append(record('FACT', 0x5C84D, text('EDID', 'PotentialFollowerFaction')))
    people = [*PEOPLE, ('TownChildFaction', 'Child', 20, 'Farm Clothes', 0)]
    for n, (faction, name, count, clothes, unique) in enumerate(people):
        out.append(record('FACT', 0x2000 + n, text('EDID', faction)))
        for k in range(count):
            form += 1
            town = 0x2100 + (k // 2 + 1) % 2 if clothes == 'Farm Clothes' else 0x2100
            flags = struct.pack('<I', k % 2 | (0x20 if unique else 0)) + bytes(20)
            race_of = RACES.get(name) or {5: 0x804, 6: 0x805, 7: 0x806}.get(k // 2 % 8, 0x801)
            out.append(record('NPC_', form, text('EDID', f'{mesh(name)}{k}'), text('FULL', f'{name} {k + 1}' if unique else name), field('ACBS', flags),
                              link('RNAM', race_of), link('DOFT', wears[clothes]), field('NAM7', struct.pack('<f', k * 30 % 101)), *(field('SNAM', struct.pack('<I', one) + bytes(4)) for one in (0x2000 + n, town, *([0x5C84D] if name == 'Housecarl' else [])))))
    chests = b''
    for n, (name, deals) in enumerate(SHOPS):
        out += [record('FLST', 0x2200 + n, text('EDID', name + 'Goods'), *(link('LNAM', word) for word in deals)), record('CONT', 0x2210 + n, text('EDID', name + 'Chest')),
                record('FACT', 0x2220 + n, text('EDID', name), field('DATA', struct.pack('<I', 0x4000)), link('VEND', 0x2200 + n), link('VENC', 0x2230 + n))]
        chests += record('REFR', 0x2230 + n, link('NAME', 0x2210 + n), field('DATA', bytes(24)))[1]
    # They stand in one room, in the groups that the game puts around it.
    room = record('CELL', 0x2240, text('EDID', 'Room'))[1] + around(0x2240, 6, around(0x2240, 8, chests))
    return plugin(1, [], out) + around(int.from_bytes(b'CELL', 'little'), 0, around(0, 2, around(0, 3, room)))


# Meshes and textures
# No clothes have more plates.
MOST = 24
# How far a wide shape moves a plate of the body that is below the cloth, so that it comes through. The second is too
# far for a repair.
UNDER = {'Red Plate': 1.5, 'Green Plate': 9}


def cut(name, wide=0):
    """Plates from the shoulders to the feet, a little different for each name. `wide` is for wider bodies."""
    whole = name
    for part in AWAY:
        whole = whole.replace(' ' + part, '')
    pick, low, out = random.Random(whole), whole.lower(), []
    width = pick.randrange(13, 20) + 3 * wide

    def row(low_half, high_half, bottom, top, steps=6):
        for n in range(steps):
            half = low_half + (high_half - low_half) * (n + .5) / steps
            out.append((-half, half, bottom + (top - bottom) * n / steps, bottom + (top - bottom) * (n + 1) / steps))
    if 'boots' in low:
        return [(-14, -4, 0, pick.randrange(12, 34)), (4, 14, 0, 20)]
    if 'cloak' in low:
        return [(-width - 6, width + 6, 20, 112)]
    row(width - 3, width + 2, 72, 112)
    row(width + (12 if any(x in low for x in ('robe', 'dress', 'coat')) else 4), width - 3, 14 if 'robe' in low or 'dress' in low else 50, 72, 8)
    if whole in TRAVEL and AWAY[0] not in name:
        out += [(-9, 9, 116, 134)]
    if whole in TRAVEL and AWAY[1] not in name:
        out += [(-width - 10, -width, 52, 66), (width, width + 10, 52, 66)]
    arm = pick.choice([60, 74, 88])
    out += [(-width - 11, -width - 1, arm, 110), (width + 1, width + 11, arm, 110), (-6, 6, 112, 118)]
    # Whatever covers the hips has their bone.
    if name == 'Mira':
        return [(*out[0], 'NPC Pelvis [Pelv]'), *out[1:]]
    # A mesh that moves names a mark and a file, here as the names of two of its plates.
    return [(*out[0], 'HDT Skinned Mesh Physics Object'), (*out[1], PHYSICS + mesh(name) + '.xml'), *out[2:]] if 'hdt' in low else out


def meshes(names):
    with tempfile.TemporaryDirectory() as folder:
        files = {name: pathlib.Path(folder, f'{n}.nif') for n, name in enumerate(names)}
        lines = [f'{file}\t' + ';'.join(','.join(map(str, plate)) for plate in cut(name)) for name, file in files.items()]
        subprocess.run([MESH], input='\n'.join(lines), text=True, check=True)
        # At its end, a mesh says how many roots it has, and which these are.
        return {name: file.read_bytes() + struct.pack('<II', 1, 0) for name, file in files.items()}


def dds(size, pixel):
    head = struct.pack('<4sIIIIIII', b'DDS ', 124, 0x100F, size, size, size * 4, 0, 1) + bytes(44)
    head += struct.pack('<IIIIIIII', 32, 0x41, 0, 32, 0xFF0000, 0xFF00, 0xFF, 0xFF000000) + struct.pack('<IIIII', 0x1000, 0, 0, 0, 0)
    return head + b''.join(bytes(pixel(x, y)) for y in range(size) for x in range(size))


def flat(red, green, blue): return dds(16, lambda x, y: (blue, green, red, 255))


def rings(name, size=128):
    pick = random.Random(name)
    rays, wide = pick.randrange(3, 9), pick.randrange(5, 12)

    def pixel(x, y):
        x, y = x - size / 2, y - size / 2
        far = math.hypot(x, y)
        return 40, 30, 30, 255 if far < size * .42 and int(far / wide) % 2 == 0 and math.sin(math.atan2(y, x) * rays + far / 9) > -.2 else 0
    return dds(size, pixel)


# Mods
def version(major, minor, patch):
    """The part of a program that says which version it is."""
    return struct.pack('<IIHHHH', 0xFEEF04BD, 0x10000, minor, major, 0, patch)


def slider_sets(folder, names, zaps=(), more=''):
    """Clothes for BodySlide: the name of each, the file it makes, and the one it is made from in `ShapeData/made up`.
    `zaps` are parts that somebody can take off. With `more`, only BodySlide can make them."""
    def slider(name, source, more=''):
        data = ''.join(f'<Data name="{name}{n}" target="Plate {n}">{source}.osd\\{name}{n}</Data>' for n in range(MOST)) if name in ('Waist', *zaps) else ''
        data += f'<Data name="{name}Skin" target="Skin">{source}.osd\\{name}Skin</Data>'
        return f'<Slider name="{name}" invert="false" small="0" big="0"{more}>{data}</Slider>'
    # BodySlide only moves the shapes that are named here.
    own = ''.join(f'<Shape target="{x}">{x}</Shape>' for x in ('Skin', *(f'Plate {n}' for n in range(MOST))))
    sets = [f'<SliderSet name="{name}"><DataFolder>made up</DataFolder><SourceFile>{source}.nif</SourceFile><OutputPath>meshes\\{folder}</OutputPath><OutputFile GenWeights="true">{file}</OutputFile>{own}{more}'
            + ''.join(slider(x, source) for x in ('Waist', 'Arms')) + ''.join(slider(x, source, ' zap="true"') for x in zaps) + '</SliderSet>'
            for name, file, source in names]
    return ('<SliderSetInfo version="1">' + ''.join(sets) + '</SliderSetInfo>').encode()


def shapes(names):
    """What clothes are made from. Each plate has a name, or no slider could mean it."""
    def shape(name, far, left, right, low, high):
        points = [((x, far, z), (x == right, z == low)) for z in (low, high) for x in (left, right)]
        return name, points, [(0, 1, 2), (1, 3, 2)], 'textures\\clothes\\coat.dds', name == 'Skin'
    files = moves(names)
    for name in names:
        plates = cut(name)
        all = [shape(f'Plate {n}', 5, *plate[:4]) for n, plate in enumerate(plates)] + ([shape('Skin', 4.5, 8, -8, 90, 108)] if name in UNDER else [])
        # Those that move name a mark and a file.
        marks = [plate[4] for plate in plates if plate[4:]]
        files[f'{TOOL}ShapeData/made up/{mesh(name)}.nif'] = bodies.nif(all, ['NPC Spine [Spn0]'], marks)
    return files


def moves(names):
    """How far the sliders move the corners of each plate, so that the program itself comes to the same as `cut`."""
    files = {}
    for name in names:
        plates, all = cut(name), {'WaistSkin': [(corner, (0, UNDER[name], 0)) for corner in range(4)]} if name in UNDER else {}
        for n, (own, wide) in enumerate(zip(plates, cut(name, 2))):
            # The widest is for 68 and more.
            all[f'Waist{n}'] = [(corner, ((wide[corner % 2] - own[corner % 2]) / .68, 0, 0)) for corner in range(4)]
            for part in AWAY:
                if own not in cut(f'{name} {part}'):
                    all[f'{part}{n}'] = [(corner, (1, 0, 0)) for corner in range(4)]
        files[f'{TOOL}ShapeData/made up/{mesh(name)}.osd'] = bodies.osd(all, '')
    return files


def clothes(name, items, more=()):
    made = meshes([item[0] for item in items])
    files = {f'{name}.esp': plugin(0, ['Skyrim.esm'], [*wear(0x1000000, items), *more])}
    for item, *_, women in items:
        for end in ['f'] if women else ['f', '']:
            files[f'meshes/{mesh(item)}{end}.nif'] = made[item]
    return name, files


def menu(name, content):
    pages = [{'pageDisplayName': 'General', 'cursorFillMode': 'topToBottom', 'content': content}]
    return json.dumps({'modName': name, 'displayName': name, 'minMcmVersion': 8, 'pages': pages}).encode()


def quests(*scripts):
    return plugin(0, ['Skyrim.esm'], [record('QUST', 0x1000800 + n, text('EDID', f'{name}Quest'), field('VMAD', menus.attached(name))) for n, name in enumerate(scripts)])


WORK = ['Work Shirt', 'Patched Tunic']
TRAVEL, AWAY = ['Wanderer Coat', 'Pilgrim Robe'], ('No Hood', 'Remove Pouches')
NOBLE, PHYSICS = ['Velvet Coat', 'Silk Dress'], 'SKSE/Plugins/hdtSkinnedMeshConfigs/'
KNIGHTS = [f'{a} {b}' for a in ('Red', 'Blue', 'Green') for b in ('Plate', 'Cloak', 'Gauntlets', 'Boots', 'Helmet')]
RUNES = [('Oak', 'Body'), ('Wolf', 'Body'), ('Raven', 'Face'), ('Knot', 'Hands')]
PAINT, SKIN = 'textures/actors/character/slavetats/', 'textures/OSkin/'
knights = meshes(KNIGHTS)
mods = [
    ('RaceMenu', {'SKSE/Plugins/skee64.dll': b'made up'}),
    ('Spell Perk Item Distributor', {'SKSE/Plugins/po3_SpellPerkItemDistributor.dll': version(7, 3, 4)}),
    ('SkyPatcher', {'SKSE/Plugins/SkyPatcher.dll': b'made up'}),
    ('MCM Helper', {'SKSE/Plugins/MCMHelper.dll': b'made up'}),
    ('BodySlide', {TOOL + 'BodySlide.exe': bodies.program()}),
    ('CBBE 3BA', bodies.files_of('3BA', 'CBBE 3BA Body', 'female', ['Waist', 'Arms', 'Hips', 'VanillaSSELo', 'VanillaSSEHi', '7B Lower', '7B Upper'], {
        'Slim': {'Waist': 0, 'Hips': 10, 'Arms': 0}, 'Strong': {'Waist': 70, 'Hips': 60, 'Arms': 100},
        # CBBE has such pairs too. This one is for clothes.
        'Strong (Outfit)': {'Waist': 40, 'Hips': 60, 'Arms': 100}, 'Tall and Slender': {'Waist': 5, 'Hips': 0, 'Arms': 20}})),
    ('HIMBO', bodies.files_of('HIMBO', 'HIMBO Body', 'male', ['Waist', 'Arms', *bodies.MEN], {'Farmhand': {'Waist': 90, 'Arms': 50}, 'Warrior': {'Waist': 20, 'Arms': 100}})),
    # The file for one of them is missing, so it cannot be built.
    ('Knights', {TOOL + 'SliderSets/Knights.osp': slider_sets('armor\\knights', [(f'{name} {body}', mesh(name), mesh(name)) for name in KNIGHTS for body in ('3BA', 'CBBE')]),
                 **shapes([name for name in KNIGHTS if name != 'Blue Helmet']), **moves(['Blue Helmet']),
                 **{f'meshes/armor/knights/{mesh(name)}_{weight}.nif': knights[name] for name in KNIGHTS for weight in (0, 1)}}),
    ('Fair Skin', {SKIN + 'Fair Skin/femalebody_1.dds': flat(190, 150, 130), SKIN + 'Fair Skin/femalehead.dds': flat(200, 160, 140)}),
    ('Weathered Men', {SKIN + 'Weathered/malebody_1.dds': flat(110, 75, 55)}),
    ('Runes', {PAINT + 'runes.json': json.dumps([{'section': 'Runes', 'name': name, 'area': area, 'texture': f'runes\\{name.lower()}.dds'} for name, area in RUNES]).encode(),
               **{f'{PAINT}runes/{name.lower()}.dds': rings(name) for name, _ in RUNES}}),
    clothes('Guards of the Holds', [('Steel Guard Set', BODY, HEAVY, 2800, 300, 0, 0), ('Knight Set', BODY, HEAVY, 3100, 500, 0, 0)]),
    clothes('Noble Wardrobe', [('Velvet Coat', BODY, CLOTH, 0, 220, RICH, 0), ('Silk Dress', BODY, CLOTH, 0, 180, RICH, 1), ('Winter Cloak', CLOAK, CLOTH, 0, 40, 0, 0)],
            # Who sells these wears one of them, and all others can still have them.
            [record('FACT', 0x1000901, text('EDID', 'JobMerchantFaction')),
             record('NPC_', 0x1000900, text('EDID', 'Nela'), text('FULL', 'Nela'), field('ACBS', struct.pack('<I', 1) + bytes(20)), link('RNAM', 0x801),
                    link('DOFT', 0x1000E01), field('SNAM', struct.pack('<I', 0x1000901) + bytes(4)))]),
    clothes('Northern Workwear', [('Work Shirt', BODY, CLOTH, 0, 4, POOR, 0), ('Patched Tunic', BODY, CLOTH, 0, 3, POOR, 0)]),
    # Nobody wears these unless somebody chooses them.
    clothes('Streetwear', [(name, BODY, CLOTH, 0, 5, POOR, 0) for name in ('Blue Jeans', 'White T-Shirt', 'Hoodie')]),
    # It dresses one innkeeper by itself.
    ('Tavern Dresses', {**clothes('Tavern Dresses', [('Tavern Dress', BODY, CLOTH, 0, 8, POOR, 1), ('Barkeeper Vest', BODY, CLOTH, 0, 8, POOR, 0)])[1],
                        'Tavern Dresses_DISTR.ini': b'Outfit = 0xE00~Tavern Dresses.esp|Innkeeper 4\n'}),
    # Neither SPID nor the plugin of NPC clothing can name its file.
    clothes('Kleidung für kalte Städte', [('Mantel der Königin', BODY, CLOTH, 0, 400, RICH, 0), ('Пальто', BODY, CLOTH, 0, 5, POOR, 0)]),
    # Its clothes are in a mod that is off.
    clothes('Warm Coats', [('Warm Coat', BODY, CLOTH, 0, 5, POOR, 0)]),
    ('Coats for Farmers', {'Coats for Farmers_DISTR.ini': b'Outfit = 0xE00~Warm Coats.esp|NONE|0x2005~Skyrim.esm\n'}),
    # Two mods with the same names, one for women and one for men. The second needs BodySlide itself.
    # In the game these are called something else.
    ('Workwear for 3BA', {TOOL + 'SliderSets/Workwear 3BA.osp': slider_sets('', [(f'Farmer {n}', mesh(name) + 'f', mesh(name)) for n, name in enumerate(WORK)]), **shapes(WORK)}),
    ('Workwear for HIMBO', {TOOL + 'SliderSets/Workwear HIMBO.osp': slider_sets('', [(f'Farmer {n}', mesh(name), mesh(name)) for n, name in enumerate(WORK)], more='<RemovedSlider name="x"/>')}),
    # A follower with a body of its own, which no slider changes, and with a dress that nobody else gets.
    ('Mira - A Follower', {**clothes('Mira', [('Star Dress', BODY, CLOTH, 0, 9, POOR, 1)], [record('NPC_', 0x1000900, text('EDID', 'Mira'), text('FULL', 'Mira'),
                                field('ACBS', struct.pack('<I', 0x21) + bytes(20)), link('RNAM', 0x801), link('DOFT', 0x1000E00), field('SNAM', struct.pack('<I', 0x5C84D) + bytes(4)))])[1],
                           **{f'meshes/actors/character/mira/femalebody_{weight}.nif': meshes(['Mira'])['Mira'] for weight in (0, 1)}}),
    ('Faster HDT-SMP', {'SKSE/Plugins/hdtSMP64.dll': b'made up'}),
    # It takes the clothes of two people away. The log below says what that did in the last game.
    ('Bath House', {'Bath House.esp': plugin(0, ['Skyrim.esm'], [record('OTFT', 0x1000800, text('EDID', 'BathHouseNothing'))]),
                    'Bath House_DISTR.ini': b'Outfit = BathHouseNothing|Innkeeper 2,Jarl 4\n'}),
    # Each outfit in three versions, which make the same file from different ones. One of them lacks its file for physics.
    ('Noble Wardrobe for 3BA', {TOOL + 'SliderSets/Noble 3BA.osp': slider_sets('', [(f'{name} 3BA{version}', mesh(name) + 'f', mesh(name + version)) for name in NOBLE for version in ('', ' (Robe)', ' (HDT)')]),
                                PHYSICS + mesh('Velvet Coat (HDT)') + '.xml': b'<system/>',
                                **shapes([name + version for name in NOBLE for version in ('', ' (Robe)', ' (HDT)')])}),
    # None of these has files for BodySlide. The first two were made for the body that is here,
    # the third for that of the game itself, and the last one for neither.
    ('Harvest Clothes', {f'meshes/harvest/{file}_{weight}.nif': bodies.worn(file, 'female', shape, wide) for weight in (0, 1)
                         for file, shape, wide in (('HarvestDress', {'Waist': 70, 'Hips': 60, 'Arms': 100}, 0), ('MillersApron', {'Hips': 10}, 0),
                                                     ('MarketDress', {('VanillaSSELo', 'VanillaSSEHi')[weight]: 100}, .01), ('OldRobe', {}, .07))}),
    # Its clothes are in an archive.
    ('Meadow Clothes', {'Meadow Clothes.esp': plugin(0, ['Skyrim.esm'], []), 'Meadow Clothes.bsa': bodies.packed([('meadow/shepherddress', 'female', [{'Hips': 10}] * 2)])}),
    # These only have files for another body.
    ('Harbor Clothes', bodies.for_bhunp('Harbor', ['Sailor Dress', 'Netmaker Coat'])),
    # Its hood and its pouches can be taken off. Its skirt too, but Atrium does not offer that.
    ('Travel Clothes for 3BA', {TOOL + 'SliderSets/Travel 3BA.osp': slider_sets('travel', [(f'{name} 3BA', mesh(name), mesh(name)) for name in TRAVEL], zaps=(*AWAY, 'No Skirt')),
                                **shapes(TRAVEL)}),
    clothes('Wild Leathers', [(f'{name} Leather', BODY, LIGHT, 2000 + 50 * n, 60 + n, 0, 0) for n, name in enumerate(('Wolf', 'Bear', 'Elk', 'Fox', 'Raven', 'Boar', 'Goat', 'Lynx', 'Hawk'))]),
    ('Better Camera', {'MCM/Config/BetterCamera/config.json': menu('BetterCamera', [
        {'id': 'bEnabled:Main', 'text': 'Enabled', 'type': 'toggle', 'help': 'Turns the camera on.', 'valueOptions': {'sourceType': 'ModSettingBool'}},
        {'id': 'fDistance:Main', 'text': 'Distance', 'type': 'slider', 'valueOptions': {'sourceType': 'ModSettingFloat', 'min': 50, 'max': 300, 'step': 5, 'formatString': '{0}'}},
        {'id': 'iToggle:Keys', 'text': 'Switch the shoulder', 'type': 'keymap', 'valueOptions': {'sourceType': 'ModSettingInt'}}]),
        'MCM/Config/BetterCamera/settings.ini': b'[Main]\nbEnabled=1\nfDistance=120\n[Keys]\niToggle=48\n'}),
    ('Quiet Steps', {'SKSE/Plugins/QuietSteps.dll': b'made up', 'SKSE/Plugins/QuietSteps.ini': b'; How loud steps are, from 0 to 1\n[General]\nfVolume=0.6\nbSneakOnly=false\n'}),
    *menus.files(quests),
]
if LARGE:
    kinds = [('Robes', BODY, CLOTH, 0, 60), ('Dress', BODY, CLOTH, 0, 90), ('Tunic', BODY, CLOTH, 0, 8), ('Leather Armor', BODY, LIGHT, 2200, 90), ('Steel Plate', BODY, HEAVY, 3300, 400),
             ('Boots', FEET, LIGHT, 600, 20), ('Gloves', HANDS, LIGHT, 500, 15), ('Hood', HEAD, CLOTH, 0, 10), ('Cloak', CLOAK, CLOTH, 0, 30), ('Helmet', HEAD, HEAVY, 1500, 80)]
    makers, colours = ('Amber', 'Birch', 'Cinder', 'Dune', 'Ember', 'Frost'), ('Red', 'Blue', 'Green', 'Grey', 'White')
    for n in range(30):
        maker = f'{makers[n % 6]} {("Tailor", "Smith", "Weaver", "Hunter", "Guard")[n // 6]}'
        items = [(f'{maker} {colour} {kind}', slot, weight, rating, price, 0, 0) for colour in colours for kind, slot, weight, rating, price in kinds]
        name, files = clothes(maker, items)
        files[f'{TOOL}SliderSets/{maker}.osp'] = slider_sets('', [(f'{item[0]} {body}', mesh(item[0]) + end, mesh(kind[0])) for item in items for kind in kinds if item[0].endswith(kind[0]) for body, end in (('3BA', 'f'), ('HIMBO', ''))])
        mods.append((name, files))
    mods.append(('Patterns', shapes([kind[0] for kind in kinds])))
    # As many looks as somebody with hundreds of mods has: 400 shapes, 60 skins and 1,500 tattoos. Most names say nothing about the kind.
    for maker, body, sliders, many in (('Fern', 'CBBE 3BA', ['Waist', 'Arms', 'Hips'], 150), ('Gorse', 'CBBE 3BA', ['Waist', 'Arms', 'Hips'], 150), ('Heath', 'HIMBO', ['Waist', 'Arms'], 100)):
        pick = random.Random(maker)
        each = ''.join(f'<Preset name="{maker} {n + 1}" set="{body} Body">' + ''.join(f'<SetSlider name="{x}" size="both" value="{pick.randrange(-40, 110)}"/>' for x in sliders) + '</Preset>'
                       for n in range(many))
        mods.append((f'Shapes by {maker}', {f'{TOOL}SliderPresets/{maker}.xml': f'<SliderPresets>{each}</SliderPresets>'.encode()}))
    for n in range(60):
        sex, tone = ('female', 'male')[n % 2], 90 + 2 * n
        mods.append((f'Skin {n + 1}', {f'{SKIN}Skin {n + 1}/{sex}{part}.dds': flat(tone, tone * 3 // 4, tone * 3 // 5) for part in ('body_1', 'head')}))
    for maker in ('Iris', 'Juniper', 'Kelp'):
        paints = [(f'{maker} {kind} {n + 1}', area) for n in range(125) for kind, area in (('Dragon', 'Body'), ('Flower', 'Body'), ('Warpaint', 'Face'), ('Band', 'Hands'))]
        own = [{'section': maker, 'name': name, 'area': area, 'texture': f'{maker}\\{name}.dds'} for name, area in paints]
        mods.append((f'Tattoos by {maker}', {f'{PAINT}{maker}.json': json.dumps(own).encode(), **{f'{PAINT}{maker}/{name}.dds': rings(name, 32) for name, _ in paints}}))
    for n in range(300):
        name, lines = f'Made-up Plugin {n}', '\n'.join(f'; How much of number {k} there is\nfNumber{k}={k}.5\nbSwitch{k}=true' for k in range(12))
        mods.append((name, {f'SKSE/Plugins/MadeUp{n}.dll': b'made up', f'SKSE/Plugins/MadeUp{n}.ini': f'[General]\n{lines}\n[Keys]\niOpenKey={2 + n % 80}\n'.encode()}))
(data / 'Skyrim.esm').write_bytes(game())
# The clothes of the game itself, for women and for men.
WOMEN, MEN = [{'VanillaSSELo': 100}, {'VanillaSSEHi': 100}], [{'PecsDecrease': 100}, {'Weight 0 to 1': 100}]
(data / 'Skyrim - Meshes0.bsa').write_bytes(bodies.packed([(f'{name}/{end}/{file}', sex, shape) for name, file in (('clothes/barkeeper', 'apron'), ('armor/scout', 'jerkin'), ('clothes/miller', 'shirt'))
                                                         for end, sex, shape in (('f', 'female', WOMEN), ('m', 'male', MEN))]))
(data / 'meshes').mkdir()
(data / 'Interface/Controls/PC').mkdir(parents=True)
# The keys of the game for what a player does: its name, then the key and the button of the mouse.
KEYS = [('Forward', '0x11', '0xff'), ('Back', '0x1f', '0xff'), ('Strafe Left', '0x1e', '0xff'), ('Strafe Right', '0x20', '0xff'), ('Activate', '0x12', '0xff'),
        ('Ready Weapon', '0x13', '0xff'), ('Left Attack/Block', '0xff', '0x1'), ('Right Attack/Block', '0xff', '0x0'), ('Toggle POV', '0x21', '0x2'),
        ('Tween Menu', '0x0f', '0xff'), ('Jump', '0x39', '0xff'), ('Sprint', '0x38', '0xff'), ('Shout', '0x2c', '0xff'), ('Sneak', '0x1d', '0xff'),
        ('Journal', '0x24', '0xff'), ('Wait', '0x14', '0xff'), ('Quicksave', '0x3f', '0xff'), ('Quickload', '0x43', '0xff')]
(data / 'Interface/Controls/PC/controlmap.txt').write_text(''.join('\t'.join(key) + '\n' for key in KEYS))
# The Creation Club: the game always loads it, and no library knows it.
CLUB = [('Studded Leather', BODY, LIGHT, 2100, 60, 0, 0)]
(data.parent / 'Skyrim.ccc').write_text('ccbgssse053-ba_leather.esl\r\n')
(data / 'ccbgssse053-ba_leather.esl').write_bytes(plugin(0x200, ['Skyrim.esm'], wear(0x1000000, CLUB)))
for name, content in meshes([name for name, *_ in [*GAME, *CLUB]]).items():
    for end in ('f', ''):
        (data / 'meshes' / f'{mesh(name)}{end}.nif').write_bytes(content)


# The library
def ask(question):
    done = subprocess.run([BRIDGE, lib, 'library'], input=json.dumps(question), capture_output=True, text=True, encoding='utf-8')
    answer = json.loads(done.stdout)
    assert 'Ok' in answer, answer
    return answer['Ok']


def profile():
    own = ask({'type': 'load'})['profiles'][0]
    return {'id': own['id'], 'revision': own['revision']}


rows = [{'variantId': ask({'fixture': n + 1, 'details': {'name': name, 'version': '1.0', 'category': 'Made up', 'author': ''},
                           'files': [[path, list(content)] for path, content in files.items()]})['variantId'], 'enabled': name != 'Warm Coats'} for n, (name, files) in enumerate(mods)]
ask({'type': 'save', 'target': profile(), 'rows': rows})
ask({'deployment': {'type': 'choose'}})
plan = ask({'deployment': {'type': 'preview', 'target': profile()}})
assert not plan['blockers'], plan['blockers']
ask({'deployment': {'type': 'apply', 'id': plan['id']}})
for program in lib.rglob('BodySlide.exe'):
    program.chmod(0o755)
# What SPID says about the last game: one had new clothes, and two stood there with nothing on.
# Never in the folder of a real person, who has documents.
log = lib.parents[2] / 'Documents/My Games/Skyrim Special Edition/SKSE/po3_SpellPerkItemDistributor.log'
lines = ['po3_SpellPerkItemDistributor v7.3.4', '\tINI : Data\\~Atrium clothing_DISTR.ini', '\tINI : Data\\Bath House_DISTR.ini']
for n, (name, file) in enumerate((('Farmer 3', '~Atrium clothing_DISTR.ini'), ('Innkeeper 2', 'Bath House_DISTR.ini'), ('Jarl 4', 'Bath House_DISTR.ini'), ('Child', 'Bath House_DISTR.ini'))):
    who = f'"{name}" [ACHR:{n + 1:08X}] (Base: "{name}" [NPC_:{n + 1:08X}])'
    lines += [f'Distribution for {who}', '\tOTFT', f'\t\tSet [OTFT:FE000801] @ {file}']
    if 'Bath' in file:
        lines.append(f'\tOutfit Set [OTFT:FE000801] is empty - {who} will appear naked.')
if not (lib.parents[2] / 'Documents').exists():
    log.parent.mkdir(parents=True)
    log.write_text(''.join(f'[21:40:07:123] {line}\n' for line in lines), encoding='utf-8')
    # And the engine of NPC looks. One of them is not in the plugins any more, and a child has nothing.
    looks = ['287 adults are known, and 267 of them have a look.', 'Farmer 3 00013BA3: shape "Slim"', 'College Mage 2 00013BA4: shape "Slim" skin "Fair Skin"', 'Whiterun Guard FF000801: shape "Warrior" skin "Weathered"', 'Whiterun Guard FF000802: shape "Strong" skin "Fair Skin" paint textures\\a.dds', 'Child 0001A6D8: nothing', 'Gone Person 0001A6D9: skin "Fair Skin"', 'Innkeeper 5 0001A69A: shape "Warrior" skin "Weathered" paint textures\\a.dds paint textures\\b.dds']
    log.with_name('AtriumLooks.log').write_text(''.join(f'[21:40:07.123] [ 412 ] [I] {line}\n' for line in looks), encoding='utf-8')
    # Atrium only looks for it if it knows which Skyrim it is.
    ask({'launcher': {'type': 'demo'}, 'target': None})
# All that Atrium keeps has the name of the catalogue, which is another one in the example.
for file in list(lib.glob('library.*')):
    file.rename(file.with_name(file.name.replace('library', 'skyrim-se', 1)))
for file in lib.glob('Pack v*.zip'):
    file.unlink()
with contextlib.closing(sqlite3.connect(lib / 'skyrim-se.sqlite3')) as own, own:
    own.execute("UPDATE game_installation SET path = replace(path, 'library.demo', 'skyrim-se.demo')")
print(len(mods), 'mods in', lib)
