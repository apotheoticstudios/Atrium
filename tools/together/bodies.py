"""Bodies with sliders for the made-up world, clothes for them, and what takes the place of BodySlide there.

A body is some tubes for its trunk, legs and arms. Head, hands and feet are files of their own, as in the game. Nothing here comes from a mod."""
import json, math, pathlib, re, struct, sys, time

HERE = str(pathlib.Path(__file__).resolve().parent)
TOOL, SHAPE = 'CalienteTools/BodySlide/', 'actors\\character\\character assets'
ROUND = 16
# Up, half as wide, half as deep. For women and for men.
TRUNK = {'female': [(62, 12, 9), (70, 14, 10), (78, 12, 8), (86, 10, 8), (94, 12, 11), (102, 13, 9), (108, 12, 7), (113, 5, 5)],
         'male': [(62, 12, 9), (70, 13, 10), (78, 13, 9), (86, 13, 9), (94, 15, 10), (102, 17, 10), (108, 15, 8), (113, 6, 6)]}
LEG = [(3, 3.5), (12, 3.5), (28, 5), (36, 4.8), (50, 7), (66, 8)]
# How far out too.
ARM = [(66, 31, 2.2), (72, 28, 2.8), (84, 22, 3.4), (96, 17, 4), (106, 13, 4.4)]
# The first ring of each is the last one of the body there. How far out, how far to the front, up, half as wide, half as deep.
PARTS = {'hands_1': [(31, 0, 66, 2.2, 2.2), (32, 0, 63, 2, 3), (34, 1, 58, 1.4, 3.4), (35, 1, 54, .8, 2), (35, 1, 53, .1, .1)],
         'feet_1': [(6.5, 0, 3, 3.5, 3.5), (6.5, 2, 2, 3.8, 6), (6.5, 4, .8, 4, 8), (6.5, 4, 0, 3.6, 7.6), (6.5, 4, 0, .1, .1)],
         'head': [(0, 0, 113, 5, 5), (0, 0, 115, 4.6, 5), (0, 1, 118, 5.4, 6.6), (0, 1, 122, 6, 7.4), (0, 0, 126, 5.4, 6.8), (0, 0, 129, 3, 4), (0, 0, 130, .1, .1)]}
# What each slider makes wider, by the part and how high it is.
SLIDERS = {'Waist': lambda part, up: part == 0 and math.exp(-((up - 86) / 9) ** 2) * 6,
           'Hips': lambda part, up: part < 2 and math.exp(-((up - 68) / 9) ** 2) * 5,
           # Not the wrists, where the hands begin.
           'Arms': lambda part, up: part == 2 and min(up - 66, 8) / 4,
           # To the shape of the body of the game itself, slim and heavy.
           'VanillaSSELo': lambda part, up: part < 2 and -.8, 'VanillaSSEHi': lambda part, up: part < 2 and .8,
           # To the shape that this body and the one of BHUNP have in common.
           '7B Lower': lambda part, up: part < 2 and up < 86 and 1, '7B Upper': lambda part, up: part < 2 and up >= 86 and 1,
           '7B Bombshell High': lambda part, up: part < 2 and 1.6}
# With these together, HIMBO looks like the men of the game. Here only two of them do something.
KNOWN = (pathlib.Path(HERE).parent / 'outfits/src/known.txt').read_text('utf-8').split('# HIMBO')[1].split(':')[1]
MEN = sorted({one.strip().rsplit(' ', 1)[0] for one in re.split('[,;]', KNOWN)})
SLIDERS |= {name: lambda part, up, more={'PecsDecrease': -.8, 'Weight 0 to 1': .8}.get(name, 0): part < 2 and more for name in MEN}


def between(table, up):
    """The line of a table for this height."""
    for low, high in zip(table, table[1:]):
        if up <= high[0]:
            share = (up - low[0]) / (high[0] - low[0])
            return [a + (b - a) * share for a, b in zip(low, high)][1:]
    return table[-1][1:]


def body(sex, values):
    """Its points, its triangles, and how far each slider moves which points. `values` go from 0 to 100."""
    rings, triangles = [], []
    for part, table, sides in ((0, TRUNK[sex], [0]), (1, LEG, [-1, 1]), (2, ARM, [-1, 1])):
        for side in sides:
            low, high = table[0][0], table[-1][0]
            count = int((high - low) / 2)
            for n in range(count + 1):
                up = low + (high - low) * n / count
                at = between(table, up)
                middle, wide, deep = {0: lambda: (0, *at), 1: lambda: (side * 6.5, at[0], at[0]), 2: lambda: (side * at[0], at[1], at[1])}[part]()
                if n:
                    start = len(rings) * ROUND
                    for k in range(ROUND):
                        a, b = start + k, start + (k + 1) % ROUND
                        triangles += [(a - ROUND, b - ROUND, a), (b - ROUND, b, a)]
                rings.append((part, up, middle, wide, deep))
            # Closed inside of the body, and open only where a hand, a foot or the head begins.
            start = (len(rings) - (count + 1 if part == 0 else 1)) * ROUND
            triangles += [(start, start + k + 1, start + k) if part == 0 else (start, start + k, start + k + 1) for k in range(1, ROUND - 1)]
    points, moves = [], {name: [] for name in SLIDERS}
    for part, up, middle, wide, deep in rings:
        for k in range(ROUND):
            x, y = math.cos(k * math.tau / ROUND), math.sin(k * math.tau / ROUND)
            place = [middle + x * wide, y * deep, up]
            for name, slider in SLIDERS.items():
                more = slider(part, up)
                if abs(more) > .05:
                    moves[name].append((len(points), (x * more, y * more, 0)))
                    place[0] += x * more * values.get(name, 0) / 100
                    place[1] += y * more * values.get(name, 0) / 100
            points.append(place)
    return points, triangles, moves


def part(sex, name):
    """The head, the hands or the feet, as a file by its path in Data."""
    points, triangles = [], []
    for side in [0] if name == 'head' else [-1, 1]:
        for n, (out, front, up, wide, deep) in enumerate(PARTS[name]):
            if name == 'head' and sex == 'male' and up < 116:
                wide, deep = wide + 1, deep + 1
            start = len(points)
            points += [((side * out + math.cos(k * math.tau / ROUND) * wide, front + math.sin(k * math.tau / ROUND) * deep, up), (k / ROUND, n / 8)) for k in range(ROUND)]
            for k in range(ROUND if n else 0):
                a, b = start + k, start + (k + 1) % ROUND
                # These go down, and a head goes up.
                triangles += [(a - ROUND, b - ROUND, a), (b - ROUND, b, a)] if name == 'head' else [(b - ROUND, a - ROUND, a), (b, b - ROUND, a)]
    content = nif([(name, points, triangles, f'textures\\actors\\character\\{sex}\\{sex}{name}.dds', True)], ['NPC Spine [Spn0]'])
    return {f'meshes/{SHAPE}/{sex}{name}.nif'.replace('\\', '/'): content}


def numbers(*all): return struct.pack(f'<{len(all)}I', *all)
def shorts(all): return struct.pack(f'<{len(all)}H', *all)
def long_text(text): return numbers(len(text)) + text.encode()


NONE = 0xFFFFFFFF
STRAIGHT = struct.pack('<9f', 1, 0, 0, 0, 1, 0, 0, 0, 1)


def nif(shapes, bones, extra=None):
    """A mesh of Skyrim Special Edition with all that a builder of outfits changes. Each of `shapes` has its name, its
    points with their places on the texture, its triangles, its texture, and whether it is skin. The first bone holds
    all of it. `extra` is a mark of the first shape and its text, such as the file with the morphs."""
    names = ['Scene Root', *bones, *(shape[0] for shape in shapes), *(extra or [])]

    def thing(name, *more):
        return numbers(names.index(name), len(more), *more, NONE, 14) + bytes(12) + STRAIGHT + struct.pack('<f', 1) + numbers(NONE)
    blocks = [('NiNode', b''), *(('NiNode', thing(bone) + numbers(0, 0)) for bone in bones)]
    more = [len(blocks)] if extra else []
    if extra:
        blocks.append(('NiStringExtraData', numbers(*(names.index(text) for text in extra))))
    roots = []
    for name, points, triangles, texture, skin in shapes:
        at, count = len(blocks), len(points)
        roots.append(at)
        # What each point has. A texture for the whole body says where the skin looks, all else says it here.
        about = struct.pack('<Q', 0x4300050000408 if skin else 0x5B0007065040A)
        looks = b'' if skin else bytes([128, 255, 128, 128, 255, 128, 128, 128])
        packed = b''.join(struct.pack('<4f2e', *place, 0, *there) + looks + struct.pack('<4e4x', 1, 0, 0, 0) for place, there in points)
        corners = shorts([at for all in triangles for at in all])
        part = numbers(1, len(packed), len(packed) // count) + about + packed + shorts([count, len(triangles), len(bones), 0, 4, *range(len(bones))])
        part += b'\1' + shorts(range(count)) + b'\1' + struct.pack('<4f', 1, 0, 0, 0) * count + b'\1' + corners + b'\1' + bytes(4 * count + 2) + about + corners
        still = STRAIGHT + struct.pack('<4f', 0, 0, 0, 1)
        weights = b''.join(struct.pack('<Hf', point, 1) for point in range(count))
        held = [still + bytes(16) + shorts([own]) + weights[:own * 6] for own in (count, *[0] * (len(bones) - 1))]
        light = numbers(5 if skin else 0, NONE, 0, NONE, 0x80401203 if skin else 0x80400203, 0x8001) + struct.pack('<4fI', 0, 0, 1, 1, at + 5)
        light += struct.pack('<4fI9f', 0, 0, 0, 1, 3, 1, 0, 80, 1, 1, 1, 1, .3, 2) + (struct.pack('<3f', 1, 1, 1) if skin else b'')
        blocks += [('BSTriShape', thing(name, *([] if roots[1:] else more)) + struct.pack('<4f', 0, 0, 70, 70) + numbers(at + 1, at + 4, NONE) + about + bytes(12)),
                   ('BSDismemberSkinInstance', numbers(at + 2, at + 3, 0, len(bones), *range(1, len(bones) + 1), 1) + shorts([0x101, 32])),
                   ('NiSkinData', still + numbers(len(bones)) + b'\1' + b''.join(held)), ('NiSkinPartition', part), ('BSLightingShaderProperty', light),
                   ('BSShaderTextureSet', numbers(9) + long_text(texture) + bytes(32))]
    kids = [*range(1, len(bones) + 1), *roots]
    blocks[0] = 'NiNode', thing('Scene Root') + numbers(len(kids), *kids, 0)
    kinds = sorted({kind for kind, _ in blocks})
    file = b'Gamebryo File Format, Version 20.2.0.7\n' + bytes([7, 0, 2, 20, 1, 12, 0, 0, 0]) + numbers(len(blocks), 100) + bytes([1, 0, 1, 0, 1, 0])
    file += shorts([len(kinds)]) + b''.join(map(long_text, kinds)) + shorts([kinds.index(kind) for kind, _ in blocks]) + numbers(*(len(block) for _, block in blocks))
    file += numbers(len(names), max(map(len, names))) + b''.join(map(long_text, names)) + numbers(0) + b''.join(block for _, block in blocks)
    return file + numbers(1, 0)


def named(name): return bytes([len(name)]) + name.encode()


def tri(moves):
    """What the sliders do, for the mods that move them in the game."""
    file = b'PIRT' + shorts([1]) + named('Body') + shorts([len(moves)])
    for name, points in moves.items():
        file += named(name) + struct.pack('<f', .001) + shorts([len(points)])
        file += b''.join(struct.pack('<Hhhh', at, *(round(n * 1000) for n in far)) for at, far in points)
    return file


def osd(moves, of='Body'):
    """The same for BodySlide, for a shape `of` this name."""
    file = b'\0DSO' + numbers(1, len(moves))
    for name, points in moves.items():
        file += named(of + name) + shorts([len(points)]) + b''.join(struct.pack('<Hfff', at, *far) for at, far in points)
    return file


def files_of(mod, name, sex, sliders, presets):
    """A mod with a body: what BodySlide needs, and the body itself as it is without a preset."""
    points, triangles, moves = body(sex, {})
    moves = {slider: moves[slider] for slider in sliders}
    own, path = f'{TOOL}ShapeData/{mod}/', f'meshes/{SHAPE}/{sex}body'.replace('\\', '/')
    lines = ''.join(f'<Slider name="{x}" invert="false" small="0" big="0"><Data name="Body{x}" target="Body">Body.osd\\Body{x}</Data></Slider>' for x in sliders)
    project = (f'<SliderSetInfo version="1"><SliderSet name="{name}"><DataFolder>{mod}</DataFolder><SourceFile>Body.nif</SourceFile><OutputPath>meshes\\{SHAPE}</OutputPath>'
               f'<OutputFile GenWeights="true">{sex}body</OutputFile><Shape target="Body">Body</Shape>{lines}</SliderSet></SliderSetInfo>')
    each = ''.join(f'<Preset name="{preset}" set="{name}">' + ''.join(f'<SetSlider name="{x}" size="both" value="{value}"/>' for x, value in values.items()) + '</Preset>'
                   for preset, values in presets.items())
    points = [(place, (n % ROUND / ROUND, 1 - place[2] / 120)) for n, place in enumerate(points)]
    bones = ['NPC Spine [Spn0]', *(['L Breast01'] if sex == 'female' else [])]
    plain = nif([('Body', points, triangles, f'textures\\actors\\character\\{sex}\\{sex}body_1.dds', True)], bones, ('BODYTRI', f'{SHAPE}\\{sex}body.tri'))
    return {f'{TOOL}SliderSets/{mod}.osp': project.encode(), f'{TOOL}SliderPresets/{mod}.xml': f'<SliderPresets>{each}</SliderPresets>'.encode(), own + 'Body.nif': plain,
            own + 'Body.osd': osd(moves), path + '_0.nif': plain, path + '_1.nif': plain, path + '.tri': tri(moves), **part(sex, 'hands_1'), **part(sex, 'feet_1')}


def worn(name, sex, values, wide=0):
    """Finished clothes from a mod without files for BodySlide: a cloth around the trunk and the legs, and the skin of a
    body in this shape. With `wide`, it is a body that nobody has here."""
    points, triangles, _ = body(sex, values)
    skin = [((x * (1 + wide), y * (1 + wide), z), (n % ROUND / ROUND, 1 - z / 120)) for n, (x, y, z) in enumerate(points)]
    # Each ring of the cloth is around one of the body.
    cloth, count = [], sum(int((table[-1][0] - table[0][0]) / 2) + 1 for table in (TRUNK[sex], LEG, LEG)) * ROUND
    for n in range(0, count, ROUND):
        ring = [place for place, _ in skin[n:n + ROUND]]
        middle = [sum(place[i] for place in ring) / ROUND for i in (0, 1)]
        for k, (x, y, z) in enumerate(ring):
            far = math.hypot(x - middle[0], y - middle[1])
            out = [(x - middle[0]) / far * .8, (y - middle[1]) / far * .8]
            cloth.append(((x + out[0], y + out[1], z), (k / ROUND, 1 - z / 120)))
    around = [corners for corners in triangles if max(corners) < count and skin[corners[0]][0][2] > 20]
    return nif([('Skin', skin, triangles, f'textures\\actors\\character\\{sex}\\{sex}body_1.dds', True), (name, cloth, around, 'textures\\clothes\\coat.dds', False)],
               ['NPC Pelvis [Pelv]', 'NPC Spine [Spn0]'])


def archive(files):
    """A `.bsa` with these files, each in a folder of its own."""
    names = [file.replace('/', '\\').rsplit('\\', 1) for file in files]
    folders, ends = sum(len(folder) + 1 for folder, _ in names), b''.join(name.encode() + b'\0' for _, name in names)
    head = b'BSA\0' + numbers(105, 36, 3, len(files), len(files), folders, len(ends), 0) + numbers(0, 0, 1, 0, 0, 0) * len(files)
    at, lists = len(head) + folders + len(files) * 17 + len(ends), b''
    for (folder, _), content in zip(names, files.values()):
        lists += named(folder + '\0') + bytes(8) + numbers(len(content), at)
        at += len(content)
    return head + lists + ends + b''.join(files.values())


def packed(all):
    """The archive of the game: both heads and clothes, which have a folder and a name, for whom they are, and the shape of
    the body in them, slim and heavy."""
    return archive({**part('female', 'head'), **part('male', 'head'), **{f'meshes/{name}_{weight}.nif': worn(name.rsplit('/', 1)[1], sex, shape[weight]) for name, sex, shape in all for weight in (0, 1)}})


def for_bhunp(mod, names):
    """Dresses with files for BodySlide, but only for women with another body."""
    thin = {'7B Lower': 100, '7B Upper': 100, '7B Bombshell High': -100}
    moves, shared = body('female', {})[2]['7B Bombshell High'], '7B Bombshell High'
    sets, files = [], {}
    for name in names:
        file = name.replace(' ', '')
        files[f'{TOOL}ShapeData/{mod}/{file}.nif'] = worn(file, 'female', thin)
        data = ''.join(f'<Data name="{of}{shared}" target="{of}">{of}.osd\\{of}{shared}</Data>' for of in ('Skin', file))
        sets.append(f'<SliderSet name="{name} BHUNP"><DataFolder>{mod}</DataFolder><SourceFile>{file}.nif</SourceFile><OutputPath>meshes\\harbor</OutputPath>'
                    f'<OutputFile GenWeights="true">{file}</OutputFile><Shape target="Skin">Skin</Shape><Shape target="{file}">{file}</Shape><Slider name="{shared}" invert="false" small="0" big="0">{data}</Slider></SliderSet>')
        for of in ('Skin', file):
            # The cloth has no arms, and its points are in the same order.
            files[f'{TOOL}ShapeData/{mod}/{of}.osd'] = osd({shared: moves}, of)
    return {f'{TOOL}SliderSets/{mod}.osp': f'<SliderSetInfo version="1">{"".join(sets)}</SliderSetInfo>'.encode(), **files}


def program():
    """The file `BodySlide.exe`, which starts `build` below."""
    return f'#!/usr/bin/env python3\nimport sys\nsys.dont_write_bytecode = True\nsys.path.insert(0, {json.dumps(HERE)})\nimport bodies\nbodies.build()\n'.encode()


def build():
    """Does as if it was BodySlide with `-gbuild <group> -p <file>?<preset> -t <folder> -tri -q`, but slowly, and no slider
    moves anything. A set without its file fails."""
    given = dict(zip(sys.argv[1:], sys.argv[2:]))
    here, output = pathlib.Path.cwd(), pathlib.Path(given['-t'])
    groups = (here / 'SliderGroups/Atrium build.xml').read_text('utf-8')
    group = re.search(rf'<Group name="{re.escape(given["-gbuild"])}">(.*?)</Group>', groups, re.S)[1]
    members, log = set(re.findall(r'<Member name="(.*?)"', group)), []
    for project in sorted((here / 'SliderSets').rglob('*.osp')):
        for own, inside in re.findall(r'<SliderSet name="(.*?)">(.*?)</SliderSet>', project.read_text('utf-8'), re.S):
            if own not in members:
                continue
            members.remove(own)
            time.sleep(2)
            folder, source, path, mesh = re.search(
                r'<DataFolder>(.*?)</DataFolder><SourceFile>(.*?)</SourceFile><OutputPath>(.*?)</OutputPath><OutputFile .*?>(.*?)</OutputFile>', inside).groups()
            shapes = here / 'ShapeData' / folder / source
            if not shapes.is_file():
                log.append(f"[Error] Failed to build '{own}': Unable to load input nif: {shapes}")
                continue
            to = output / path.replace('\\', '/')
            to.mkdir(parents=True, exist_ok=True)
            for end in '01':
                (to / f'{mesh}_{end}.nif').write_bytes(shapes.read_bytes())
    (here / 'Log_BS.txt').write_text('\n'.join(log), 'utf-8')
