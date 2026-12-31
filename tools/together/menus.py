"""Made-up mods with settings of each kind that Mod settings can read. Used by world.py."""
import json, struct

# The steps of a compiled script that are used here: their numbers, and how many arguments they have.
STEPS = {'add': (1, 3), 'mod': (9, 3), 'not': (10, 2), 'assign': (13, 2), 'cast': (14, 2), 'equal': (15, 3), 'jump': (20, 1),
         'if': (21, 2), 'unless': (22, 2), 'call': (23, 3), 'static': (25, 3), 'return': (26, 1), 'array': (30, 2), 'put': (33, 3)}


def script(name, parent, variables, functions):
    """A compiled script. `variables` are (type, name, value). `functions` are (state, name, parameters, variables, steps):
    both lists as 'int option', and each step as a line in which texts stand in quotes."""
    texts = []

    def text(word):
        if word not in texts:
            texts.append(word)
        return struct.pack('>H', texts.index(word))

    def value(word):
        if word.startswith('"'):
            return b'\2' + text(word[1:])
        if word in ('none', 'true', 'false'):
            return {'none': b'\0', 'true': b'\5\1', 'false': b'\5\0'}[word]
        for kind, form, read in ((b'\3', '>i', int), (b'\4', '>f', float)):
            try:
                return kind + struct.pack(form, read(word))
            except ValueError:
                pass
        return b'\1' + text(word)

    def typed(all):
        return struct.pack('>H', len(all)) + b''.join(text(one.split()[1]) + text(one.split()[0]) for one in all)

    def step(line):
        words = [word for n, part in enumerate(line.split('"')) for word in (['"' + part] if n % 2 else part.split())]
        number, fixed = STEPS[words[0]]
        first, more = words[1:1 + fixed], words[1 + fixed:]
        count = value(str(len(more))) if number in (23, 25) else b''
        return bytes([number]) + b''.join(map(value, first)) + count + b''.join(map(value, more))

    body = text(name) + bytes(4) + text(parent) + bytes(8) + struct.pack('>H', len(variables))
    for kind, own, first in variables:
        body += text(own) + text(kind) + bytes(4) + value(first)
    states = sorted({function[0] for function in functions})
    body += struct.pack('>HH', 0, len(states))
    for state in states:
        own = [function for function in functions if function[0] == state]
        body += text(state) + struct.pack('>H', len(own))
        for _, called, parameters, inside, steps in own:
            lines = [line for line in map(str.strip, steps.splitlines()) if line]
            body += text(called) + bytes(9) + typed(parameters) + typed(inside) + struct.pack('>H', len(lines)) + b''.join(map(step, lines))
    names = struct.pack('>H', len(texts)) + b''.join(struct.pack('>H', len(one.encode())) + one.encode() for one in texts)
    return bytes([0xFA, 0x57, 0xC0, 0xDE, 3, 2, 0, 1]) + bytes(14) + names + bytes([0, 0, 0, 0, 1]) + body


def attached(name):
    """The script of a quest, as its plugin has it."""
    return struct.pack('<HHHH', 5, 2, 1, len(name)) + name.encode() + bytes(3)


def lanterns():
    """A menu of SkyUI, which keeps its settings in the save: only its script says what is in it."""
    variables = [('bool', 'burns', 'true'), ('int', 'style', '0'), ('float', 'oil', '7.0'), ('int', 'hotkey', '38'), ('string[]', 'shapes', 'none'),
                 *(('int', name, '0') for name in ('oidBurns', 'oidOil', 'oidStyle'))]
    return script('LanternMenu', 'SKI_ConfigBase', variables, [
        ('', 'OnConfigInit', [], ['string[] all'], '''
            assign ::ModName_var "Lanterns of the North"
            array all 2
            put all 0 "Light"
            put all 1 "Keys and more"
            assign ::Pages_var all
            array shapes 3
            put shapes 0 "Round"
            put shapes 1 "Square"
            put shapes 2 "Long"'''),
        ('', 'Named', ['int number'], ['bool is', 'string text'], '''
            equal is number 0
            unless is 3
            assign text "Dim"
            jump 2
            assign text "Bright"
            return text'''),
        ('', 'OnPageReset', ['string page'], ['bool is', 'int none', 'string text'], '''
            equal is page "Light"
            unless is 13
            call SetCursorFillMode self none 2
            call AddHeaderOption self none "Flame" 0
            call AddToggleOption self oidBurns "Lanterns burn" burns 0
            call AddSliderOption self oidOil "Oil" oil "{1} drops" 0
            call Named self text style
            call AddTextOption self oidStyle "Brightness" text 0
            call SetCursorPosition self none 1
            call AddHeaderOption self none "Look" 0
            call AddMenuOptionST self none "SHAPE" "Shape" "Round" 0
            call AddColorOption self none "Colour of the light" 16744448 0
            call AddInputOption self none "Name on the sign" "Old lamp" 0
            return none
            call AddHeaderOption self none "Hotkeys" 0
            call AddKeyMapOption self none "Light the lantern" hotkey 4
            call AddKeyMapOption self none "Put it away" 48 0
            call AddTextOption self none "Reset everything" "Press" 0'''),
        ('', 'OnOptionHighlight', ['int option'], ['bool is', 'int none'], '''
            equal is option oidBurns
            unless is 3
            call SetInfoText self none "Whether lanterns burn when you find them. Those of the guards always do."
            return none
            equal is option oidOil
            unless is 2
            call SetInfoText self none "How much oil a lantern has when it is new."'''),
        ('', 'OnOptionSliderOpen', ['int option'], ['bool is', 'int none'], '''
            equal is option oidOil
            unless is 5
            call SetSliderDialogStartValue self none oil
            call SetSliderDialogDefaultValue self none 7.0
            call SetSliderDialogRange self none 0.0 10.0
            call SetSliderDialogInterval self none 0.5'''),
        ('', 'OnOptionSelect', ['int option'], ['bool is', 'int none', 'string text'], '''
            equal is option oidStyle
            unless is 6
            add style style 1
            mod style style 2
            call Named self text style
            call SetTextOptionValue self none option text false
            return none'''),
        ('SHAPE', 'OnMenuOpenST', [], ['int none'], '''
            call SetMenuDialogOptions self none shapes
            call SetMenuDialogDefaultIndex self none 0'''),
        ('SHAPE', 'OnHighlightST', [], ['int none'], 'call SetInfoText self none "The form of the glass."'),
    ])


def weather():
    """A menu of MCM Helper with everything that one can have."""
    def one(kind, id, text, more={}, **options):
        source = {'t': 'Bool', 'c': 'Int', 's': 'Float', 'e': 'Int', 'i': 'String'}[kind[0]]
        return {'type': kind, 'id': id, 'text': text, 'valueOptions': {'sourceType': f'ModSetting{source}', **options}, **more}
    head = lambda text, **more: {'type': 'header', 'text': text, **more}
    pages = [
        ('$General', [
            head('$Storms'),
            one('toggle', 'bStorms:Main', '$StormsOn', {'groupControl': 1, 'help': '$StormsHelp'}),
            one('slider', 'fChance:Main', 'Chance of a storm', {'groupCondition': 1, 'help': 'Each hour.'}, min=0, max=100, step=5, formatString='{0}%'),
            one('slider', 'fWind:Main', 'Wind', {'groupCondition': 1}, min=0.5, max=3, step=0.1, formatString='{1}x'),
            one('stepper', 'iThunder:Main', 'Thunder', {'groupCondition': 1}, options=['Never', 'Far away', 'Everywhere']),
            head('Rain', position=1),
            one('enum', 'iRain:Rain', 'Rain in towns', {'help': 'What the people of a town do when it rains.'}, options=['As before', 'They go inside', 'They run']),
            {'type': 'menu', 'id': 'sDrops:Rain', 'text': 'Drops', 'valueOptions': {'sourceType': 'ModSettingString', 'options': ['Small', 'Large']}},
            one('color', 'rFog:Rain', 'Colour of the fog'),
            one('input', 'sName:Rain', 'Name of the wind'),
            {'type': 'text', 'text': 'Only the game can do this', 'valueOptions': {'value': 'Press'}},
        ]),
        ('Hotkeys', [
            {'type': 'keymap', 'id': 'CallStorm', 'text': 'Call a storm', 'help': 'Works only under the open sky.'},
            {'type': 'keymap', 'id': 'StopStorm', 'text': 'Stop the storm'},
            one('toggle', 'bShift:Keys', 'Only together with Shift'),
        ]),
        ('In the save', [
            {'type': 'slider', 'text': 'Storms so far', 'valueOptions': {'sourceType': 'GlobalValue', 'sourceForm': 'Storms.esp|800', 'min': 0, 'max': 100, 'step': 1}},
        ]),
    ]
    menu = {'modName': 'Storms', 'displayName': '$Name', 'minMcmVersion': 8, 'cursorFillMode': 'topToBottom',
            'pages': [{'pageDisplayName': name, 'cursorFillMode': 'topToBottom', 'content': content} for name, content in pages]}
    keys = {'modName': 'Storms', 'keybinds': [{'id': id, 'desc': text, 'action': {'type': 'SendEvent', 'form': 'Storms.esp|801'}} for id, text in (('CallStorm', 'Call a storm'), ('StopStorm', 'Stop the storm'))]}
    texts = '$Name\tStorms of Skyrim\r\n$General\tWeather\r\n$Storms\tStorms\r\n$StormsOn\tStorms can come\r\n$StormsHelp\tWithout it, the weather is that of the game.\\nWhat has begun already goes on until its end.\r\n'
    return {'MCM/Config/Storms/config.json': json.dumps(menu).encode(), 'MCM/Config/Storms/keybinds.json': json.dumps(keys).encode(),
            'Interface/translations/Storms_english.txt': b'\xff\xfe' + texts.encode('utf-16-le'),
            'MCM/Config/Storms/settings.ini': b'[Main]\r\nbStorms=1\r\nfChance=20\r\nfWind=1.0\r\niThunder=1\r\n[Rain]\r\niRain=0\r\nsDrops=Small\r\nrFog=128,128,128\r\nsName=Kyne\r\n[Keys]\r\nbShift=0\r\n'}


def wheel():
    """A page of dMenu."""
    def one(kind, name, section, id, default, more={}, help=''):
        return {'type': kind, 'text': {'name': name, 'desc': help}, 'ini': {'section': section, 'id': id}, 'default': default, **more}
    page = {'ini': r'Data\SKSE\Plugins\HandWheel.ini', 'data': [
        {'type': 'group', 'text': {'name': 'Wheel'}, 'entries': [
            one('checkbox', 'Show the wheel', 'Wheel', 'Show', True, {'control': {'id': 'show'}}),
            one('slider', 'Size', 'Wheel', 'Size', 1.0, {'style': {'min': .5, 'max': 2, 'step': .1}}, 'How large it is on the screen.'),
            one('dropdown', 'Corner', 'Wheel', 'Corner', 1, {'options': ['Left', 'Right']}),
            one('color', 'Colour', 'Wheel', 'Colour', {'r': .8, 'g': .7, 'b': .4, 'a': 1})]},
        {'type': 'group', 'text': {'name': 'Use'}, 'entries': [one('keymap', 'Open it', 'Use', 'Key', 47), one('textbox', 'Title', 'Use', 'Title', 'Hands')]}]}
    return {'SKSE/Plugins/dMenu/customSettings/Hand Wheel.json': json.dumps(page).encode()}


def files(plugin):
    """The mods. `plugin` makes one with quests that have these scripts."""
    return [
        ('SkyUI', {'SkyUI_SE.esp': plugin(), 'Scripts/SKI_ConfigBase.pex': script('SKI_ConfigBase', 'Quest', [], [])}),
        ('Lanterns of the North', {'Lanterns.esp': plugin('LanternMenu'), 'Scripts/LanternMenu.pex': lanterns()}),
        ('Storms of Skyrim', {'Storms.esp': plugin(), **weather()}),
        ('Hand Wheel', wheel()),
        ('Swift Arrows', {'SKSE/Plugins/SwiftArrows.dll': b'made up', 'SKSE/Plugins/SwiftArrows.toml':
                          b'# Arrows fly faster\n[Arrows]\n# How fast arrows are. Range 0.5 - 3.0\nSpeed = 1.5\n# 0 - off, 1 - player only, 2 - all\nWho = 1\n# Lets arrows fall\nGravity = true\n\n[Look]\n# The trail behind an arrow\nTrailColor = "B3232B"\nTrail = "smoke"\n\n[Keys]\n# The scan code of the key for one very fast arrow, 0 for none\nQuickShot = 34\n'}),
        ('Trade Routes', {'SKSE/Plugins/TradeRoutes.dll': b'made up', 'SKSE/Plugins/TradeRoutes.json':
                          json.dumps({'Enabled': True, 'Caravans': {'Count': 4, 'Guards': 2, 'Greeting': 'Well met'}, 'Prices': {'Food': 1.25, 'Weapons': 0.9}}, indent=2).encode()}),
        # This one counts keys as Windows does, and says so.
        ('Wide View', {'SKSE/Plugins/WideView.dll': b'made up', 'SKSE/Plugins/WideView.ini':
                       b'[Keys]\r\n; Opens the menu. 0x24 is Home, and F1-F12 are 0x70 to 0x7B\r\nMenuKey=0x24\r\n; Looks far away\r\nFarKey=0x76\r\n[View]\r\n; How wide, from 60 to 120\r\nfWidth=90\r\n'}),
        # Keys by their names, buttons of a controller, and remarks below what they are about.
        ('Night Walk', {'SKSE/Plugins/NightWalk.dll': b'made up', 'SKSE/Plugins/NightWalk.ini':
                        b'[Hotkeys]\n; Lights the lamp\nsLamp = RCtrl+N\n; Calls the dog\nsDog =\n[GamePad]\nLampButton = 274\n[Walk]\niPace = 1\n; How fast one walks.\n;   0  Slow     1  As the others (default)\n;   2  In a hurry\n\niStaySeconds = 0\n; How many seconds one stands still at a corner (0 = off).\n\nLampColor = 0xFFCC66\n; The light of the lamp.\n\nsCorner = TL\n; Where the map is. Options: TL, TR, BL or BR. At 1080p.\n\n'}),
        # An old editor on Windows wrote this one.
        ('Old Songs', {'SKSE/Plugins/OldSongs.dll': b'made up', 'SKSE/Plugins/OldSongs.ini': '[Songs]\r\n; Für jede Taverne\r\nbPlay=1\r\nsFirst=Räuberlied\r\n'.encode('cp1252')}),
        ('Loot Window', {'SKSE/Plugins/LootWindow.dll': b'made up', 'SKSE/Plugins/LootWindow.json':
                         b'// How the window looks\n{\n  // How many lines it has. Range: 3 - 20\n  "lines": 7,\n  /* "old": 1, */\n  "showWeight": true // beside each thing\n}\n'}),
        # The defaults, and beside them what somebody changed. An update replaces the first one.
        ('Cloth and Hair that move', {'SKSE/Plugins/hdtSkinnedMeshConfigs/configs.json':
                                      json.dumps({'smp': {'names': [], 'moveHair': True, 'budgetMs': 3.0, 'mostPeople': 5}, 'wind': {'enabled': True, 'strength': 2.0}}, indent=2).encode(),
                                      # Choices for many settings at once.
                                      **{f'SKSE/Plugins/hdtSkinnedMeshConfigs/configsPresets/{name}.json': json.dumps({'smp': {'moveHair': hair, 'budgetMs': budget, 'mostPeople': most}}).encode()
                                         for name, hair, budget, most in [('Performance', False, 1.5, 3), ('Reasonable', True, 3.0, 5), ('Quality', True, 5.0, 40)]}}),
        ('Light and Shadow', {'SKSE/Plugins/CommunityShaders/SettingsUser.json':
                              json.dumps({'Version': '2-2-2-0', 'Menu': {'ToggleKey': 35}, 'Clouds': {'Opacity': 0.800000011920929}}, indent=4).encode()}),
        # Keys that are held together: as one text, and as a key with switches beside it. Both are Shift + O.
        ('Photo Album', {'SKSE/Plugins/PhotoAlbum.dll': b'made up', 'SKSE/Plugins/PhotoAlbum.ini':
                         b'[Keys]\r\n; Opens the album. DirectX scan codes, several with +, as in 0x1D+0x2F\r\nOpenKeys=0x2A+0x18\r\n'
                         b'; Takes a picture (DirectX scan code)\r\nPictureKey=0x44\r\nPictureKeyShift=1\r\nPictureKeyCtrl=0\r\n'
                         b'[Look]\r\n; Options: Plain, Wood, Gold\r\nFrame=WOOD\r\n; What one can see through it\r\nTintColor=#918A81AD\r\n',
                         # How its own menu looks is not in the folder for plugins.
                         'Interface/PhotoAlbum/styles.ini': b'[Window]\r\nrBorderColor = #918A81AD\r\nfBorderSize = 3.500\r\n[Text]\r\nrColor = #FFFFFFFF\r\n'}),
        ('Item Finder', {'SKSE/Plugins/Modex.dll': b'made up', 'Interface/Modex/user/settings.json':
                         json.dumps({'Fullscreen': False, 'Global Font Size': 16, 'Open Menu Keybind': 211, 'Open Menu Modifier': 0}, indent=4).encode()}),
        ('Quick Notes', {'SKSE/Plugins/QuickNotes.dll': b'made up', 'SKSE/Plugins/QuickNotes.ini':
                         b'[Keys]\r\n; DirectX scan code\r\nNoteKey=0x18\r\nNoteKeyShift=1\r\nNoteKeyAlt=0\r\n',
                         'SKSE/Plugins/QuickNotes/Style.ini': b'[Paper]\r\n; Range 8 - 40\r\niSize=14\r\n'}),
        # Skyrim takes these keys at each start: Sneak, the 14th in controlmap.txt, is C. The mouse and the controller have none.
        ('Keys of a Friend', {'ControlMap_Custom.txt': bytes([2, 0, 8, 13, 0, 0, 0, 0x2E]) + bytes([2, 0, 3]) * 2}),
    ]
