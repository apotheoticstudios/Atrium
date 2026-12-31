"""Bodies with sliders for the made-up world, clothes for them, and what takes the place of BodySlide there.

A body is some tubes for its trunk, legs and arms, without a head. Nothing here comes from a mod."""
import json, math, pathlib, re, struct, sys, time

HERE = str(pathlib.Path(__file__).resolve().parent)
TOOL, SHAPE = 'CalienteTools/BodySlide/', 'actors\\character\\character assets'
ROUND = 16
# Up, half as wide, half as deep. For women and for men.
TRUNK = {'female': [(62, 12, 9), (70, 14, 10), (78, 12, 8), (86, 10, 7), (94, 12, 9), (102, 13, 8), (108, 12, 7), (113, 5, 5)],
         'male': [(62, 12, 9), (70, 13, 10), (78, 13, 9), (86, 13, 9), (94, 15, 10), (102, 17, 10), (108, 15, 8), (113, 6, 6)]}
LEG = [(3, 3.5), (12, 3.5), (28, 5), (36, 4.8), (50, 7), (66, 8)]
# How far out too.
ARM = [(66, 31, 2.2), (72, 28, 2.8), (84, 22, 3.4), (96, 17, 4), (106, 13, 4.4)]
# What each slider makes wider, by the part and how high it is.
SLIDERS = {'Waist': lambda part, up: part == 0 and math.exp(-((up - 86) / 9) ** 2) * 6,
           'Hips': lambda part, up: part < 2 and math.exp(-((up - 68) / 9) ** 2) * 5,
           'Arms': lambda part, up: part == 2 and 2}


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
    points, moves = [], {name: [] for name in SLIDERS}
    for part, up, middle, wide, deep in rings:
        for k in range(ROUND):
            x, y = math.cos(k * math.tau / ROUND), math.sin(k * math.tau / ROUND)
            place = [middle + x * wide, y * deep, up]
            for name, slider in SLIDERS.items():
                more = slider(part, up)
                if more and more > .05:
                    moves[name].append((len(points), (x * more, y * more, 0)))
                    place[0] += x * more * values.get(name, 0) / 100
                    place[1] += y * more * values.get(name, 0) / 100
            points.append(place)
    return points, triangles, moves


def numbers(*all): return struct.pack(f'<{len(all)}I', *all)
def shorts(all): return struct.pack(f'<{len(all)}H', *all)
def long_text(text): return numbers(len(text)) + text.encode()


def nif(sex, points, triangles):
    """A mesh with one shape and bones, as Skyrim Special Edition has it."""
    count = len(points)
    part = numbers(1, count * 16, 16) + bytes([4, 0, 0, 0, 0, 0x10, 0, 0]) + b''.join(struct.pack('<ffff', *point, 0) for point in points)
    part += shorts([count, len(triangles), 1, 0, 4, 0]) + b'\1' + shorts(range(count)) + b'\1' + bytes(count * 16) + b'\1' + shorts([0] * len(triangles) * 3)
    part += b'\1' + bytes(count * 4 + 2 + 8) + shorts([at for corners in triangles for at in corners])
    texts = ['Scene Root', 'Body', 'BODYTRI', f'{SHAPE}\\{sex}body.tri', 'NPC Spine [Spn0]', *(['L Breast01'] if sex == 'female' else [])]
    bones = len(texts) - 4
    texture = long_text(f'textures\\actors\\character\\{sex}\\{sex}body_1.dds') + long_text('')
    blocks = [(0, numbers(0)), *((0, numbers(4 + bone)) for bone in range(bones)), (1, numbers(1, 0)),
              (2, numbers(0, 0, 0, bones, *range(1, bones + 1))), (3, part), (4, numbers(2) + texture), (5, numbers(2, 3))]
    kinds = ['NiNode', 'BSTriShape', 'BSDismemberSkinInstance', 'NiSkinPartition', 'BSShaderTextureSet', 'NiStringExtraData']
    file = b'Gamebryo File Format, Version 20.2.0.7\n' + bytes([7, 0, 2, 20, 1, 12, 0, 0, 0]) + numbers(len(blocks), 100) + bytes([1, 0, 1, 0, 1, 0])
    file += shorts([len(kinds)]) + b''.join(map(long_text, kinds)) + shorts([kind for kind, _ in blocks]) + numbers(*(len(block) for _, block in blocks))
    file += numbers(len(texts), 99) + b''.join(map(long_text, texts)) + numbers(0) + b''.join(block for _, block in blocks)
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
               f'<OutputFile GenWeights="true">{sex}body</OutputFile>{lines}</SliderSet></SliderSetInfo>')
    each = ''.join(f'<Preset name="{preset}" set="{name}">' + ''.join(f'<SetSlider name="{x}" size="both" value="{value}"/>' for x, value in values.items()) + '</Preset>'
                   for preset, values in presets.items())
    plain = nif(sex, points, triangles)
    return {f'{TOOL}SliderSets/{mod}.osp': project.encode(), f'{TOOL}SliderPresets/{mod}.xml': f'<SliderPresets>{each}</SliderPresets>'.encode(), own + 'Body.nif': plain,
            own + 'Body.osd': osd(moves), path + '_0.nif': plain, path + '_1.nif': plain, path + '.tri': tri(moves)}


def program():
    """The file `BodySlide.exe`, which starts `build` below."""
    return f'#!/usr/bin/env python3\nimport sys\nsys.dont_write_bytecode = True\nsys.path.insert(0, {json.dumps(HERE)})\nimport bodies\nbodies.build()\n'.encode()


def build():
    """Does what BodySlide does with `-gbuild <group> -p <file>?<preset> -t <folder> -tri -q`, but slowly. The wider the
    waist of the preset, the wider are the clothes: `ShapeData` has each of them as `<name>.nif`, `<name> 1.nif`
    and `<name> 2.nif`. Without a part, it is `<name> <part>`. A set without its file fails."""
    given = dict(zip(sys.argv[1:], sys.argv[2:]))
    here, output = pathlib.Path.cwd(), pathlib.Path(given['-t'])
    file, name = given['-p'].split('?')
    text = pathlib.Path(file).read_text('utf-8')
    preset = re.search(rf'<Preset name="{re.escape(name)}".*?(</Preset>|$)', text, re.S)
    values = {slider: float(value) for slider, value in re.findall(r'<SetSlider name="(.*?)" size="\w+" value="(.*?)"', preset[0] if preset else '')}
    groups = (here / 'SliderGroups/Atrium build.xml').read_text('utf-8')
    group = re.search(rf'<Group name="{re.escape(given["-gbuild"])}">(.*?)</Group>', groups, re.S)[1]
    choices = here / 'BuildSelection.xml'
    off = re.findall(r'<ZapChoice project="(.*?)" zap="(.*?)" choice="true"', choices.read_text('utf-8') if choices.exists() else '')
    members, log = set(re.findall(r'<Member name="(.*?)"', group)), []
    for project in sorted((here / 'SliderSets').rglob('*.osp')):
        for own, inside in re.findall(r'<SliderSet name="(.*?)">(.*?)</SliderSet>', project.read_text('utf-8'), re.S):
            if own not in members:
                continue
            members.remove(own)
            time.sleep(min(.3, 20 / (len(members) + 1)))
            folder, source, path, weights, mesh = re.search(
                r'<DataFolder>(.*?)</DataFolder><SourceFile>(.*?)</SourceFile><OutputPath>(.*?)</OutputPath><OutputFile GenWeights="(\w+)">(.*?)</OutputFile>', inside).groups()
            shapes = here / 'ShapeData' / folder / source
            if not shapes.is_file():
                log.append(f"[Error] Failed to build '{own}': Unable to load input nif: {shapes}")
                continue
            to = output / path.replace('\\', '/')
            to.mkdir(parents=True, exist_ok=True)
            if source == 'Body.nif':
                sex = mesh.removesuffix('body')
                points, triangles, moves = body(sex, values)
                made = nif(sex, points, triangles)
                (to / f'{mesh}.tri').write_bytes(tri(moves))
            else:
                wide = min(2, int(values.get('Waist', 0) // 34))
                stem = shapes.stem + ''.join(sorted(part.title().replace(' ', '') for name, part in off if name == own))
                made = shapes.with_stem(f'{stem} {wide}' if wide else stem).read_bytes()
            for end in ('_0', '_1') if weights == 'true' else ('',):
                (to / f'{mesh}{end}.nif').write_bytes(made)
    (here / 'Log_BS.txt').write_text('\n'.join(log), 'utf-8')
