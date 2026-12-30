//! All programs are texts that nobody starts. Everything is in temporary folders.
use super::*;
use crate::{launcher::LaunchAction, plugins::tests::World, runs::Made as Took, Row};

const XEDIT: [(&str, &[u8]); 6] = [
    ("SSEEdit 4.1.5/SSEEdit.exe", b"32"),
    ("SSEEdit 4.1.5/SSEEdit64.exe", b"64"),
    ("SSEEdit 4.1.5/SSEEditQuickAutoClean.exe", b"clean"),
    ("SSEEdit 4.1.5/Edit Scripts/Export.pas", b"script"),
    ("SSEEdit 4.1.5/Themes/Dark.vsf", b"theme"),
    ("Read me.txt", b"Hi"),
];
const LODS: [(&str, &[u8]); 6] = [
    ("DynDOLOD/DynDOLODx64.exe", b"dyn 1"),
    ("DynDOLOD/TexGenx64.exe", b"tex 1"),
    ("DynDOLOD/Edit Scripts/DynDOLOD/DynDOLOD_SSE.ini", b"a=1"),
    ("DynDOLOD/Edit Scripts/DynDOLOD/TexGen_SSE.ini", b"b=1"),
    ("DynDOLOD/Edit Scripts/DynDOLOD/Presets/High.ini", b"high"),
    ("DynDOLOD/docs/Start.html", b"help"),
];

struct Lab {
    world: World,
    places: Places,
}
impl Lab {
    fn new() -> Self {
        let mut world = World::new();
        world.choose_game(&[("Data/Skyrim.esm", b"made up")]);
        let root = world.dir.path().canonicalize().unwrap();
        let places = Places {
            programs: Some(root.join("Drive").join(FOLDER)),
            refused: vec![(root.join("Drive/Users"), "your user folder")],
            ..Places::default()
        };
        fs::create_dir_all(root.join("Drive/Users")).unwrap();
        Self { world, places }
    }
    fn root(&self) -> PathBuf {
        self.world.dir.path().canonicalize().unwrap()
    }
    fn base(&self) -> PathBuf {
        self.root().join("Drive").join(FOLDER)
    }
    fn import(&mut self, name: &str, version: &str, files: &[(&str, &[u8])]) -> String {
        let path = self.world.zip(&format!("{name} {version}"), files);
        let details = World::details(name, version);
        let done = self.world.store.import_zip(&path, details, |_| true);
        done.unwrap().variant_id
    }
    fn state(&mut self) -> Programs {
        let target = self.world.target();
        self.world.store.programs(&target, &self.places).unwrap()
    }
    fn set_up(&mut self, id: &str) -> Result<SetUp> {
        let store = &mut self.world.store;
        store.set_up_program(id, None, &self.places, |_| true)
    }
    fn tools(&mut self) -> Vec<super::super::Tool> {
        let action = LaunchAction::Status {};
        let state = self.world.store.launcher(None, action, None);
        state.unwrap().tools
    }
    fn tool(&mut self, name: &str) -> super::super::Tool {
        let tools = self.tools().into_iter();
        tools.into_iter().find(|tool| tool.name == name).unwrap()
    }
    fn remove(&mut self, name: &str) {
        let id = self.tool(name).id;
        let action = LaunchAction::RemoveTool { id };
        self.world.store.launcher(None, action, None).unwrap();
    }
    fn lacks(&mut self, name: &str) -> Vec<&'static str> {
        let id = self.tool(name).id;
        self.state().lacks.remove(&id).unwrap_or_default()
    }
    /// Every file below the folder for tools.
    fn files(&self) -> Vec<String> {
        let list = atrium_scan::list(&self.base(), |_| false, |_| true).unwrap();
        let mut all: Vec<_> = list
            .folders
            .iter()
            .flat_map(|(folder, files)| {
                files
                    .iter()
                    .map(move |file| format!("{folder}/{}", file.name))
            })
            .collect();
        all.sort();
        all
    }
}

#[test]
fn only_an_archive_of_nothing_but_a_program_is_one() {
    let mut lab = Lab::new();
    let is = |id: String| id.starts_with(PROGRAM);
    assert!(is(lab.import("SSEEdit", "4.1.5", &XEDIT)));
    assert!(is(lab.import("DynDOLOD", "3", &LODS)));
    let flat = [("xEdit64.exe", &b"x"[..]), ("Edit Scripts/a.pas", b"a")];
    assert!(is(lab.import("xEdit", "1", &flat)));
    for (name, more) in [
        ("Mesh", "meshes/a.nif"),
        ("Plugin", "Oak.esp"),
        ("Data", "Data/a.txt"),
        ("Inside", "DynDOLOD/textures/a.dds"),
        ("Pandora", "Tools/Pandora Behaviour Engine+.exe"),
        ("Installer", "fomod/ModuleConfig.xml"),
    ] {
        let mut files = LODS.to_vec();
        let xml = b"<config><moduleName>x</moduleName></config>";
        files.push((more, xml));
        assert!(!is(lab.import(name, "1", &files)), "{name}");
    }
    // LOD that somebody made is a mod.
    let lods = [("DynDOLOD/a.txt", &b"a"[..]), ("DynDOLOD.esp", b"b")];
    assert!(!is(lab.import("Output", "1", &lods)));
}

#[test]
fn a_program_never_gets_into_a_profile_and_satisfies_what_needs_it() {
    let mut lab = Lab::new();
    let id = lab.import("SSEEdit", "4.1.5", &XEDIT);
    lab.world.rows.push(Row {
        variant_id: id.clone(),
        enabled: true,
    });
    lab.world.save();
    let view = lab.world.store.execute(crate::Action::Load).unwrap();
    assert!(view.profiles.iter().all(|profile| profile.rows.is_empty()));
    let files = lab.world.store.list_files(&id).unwrap();
    // The folder in the archive and what is beside it stay out.
    assert_eq!(files.len(), 5);
    assert!(files.iter().any(|file| file.path == "SSEEdit64.exe"));
    // What it is for some mod that lists it.
    let oak = lab.world.add("Oak", &[("oak.txt", b"oak")]);
    let view = lab.world.store.execute(crate::Action::Load).unwrap();
    let oak = view.variants.iter().find(|v| v.id == oak).unwrap();
    let need = crate::needs::Need {
        mod_id: None,
        nexus_mod: Some(164),
        name: "SSEEdit".into(),
        note: String::new(),
        optional: false,
    };
    lab.world.store.set_needs(&oak.mod_id, &[need]).unwrap();
    let unmet = |lab: &Lab| lab.world.store.unmet_needs("default").unwrap().len();
    assert_eq!(unmet(&lab), 1);
    let file = crate::NexusFile {
        mod_id: 164,
        file_id: 1,
    };
    lab.world.store.set_nexus_file(&id, file).unwrap();
    assert_eq!(unmet(&lab), 0);
    // The same archive again is the same version.
    assert_eq!(lab.import("SSEEdit", "4.1.5", &XEDIT), id);
}

#[test]
fn a_program_gets_a_folder_and_a_place_in_the_list_once() {
    let mut lab = Lab::new();
    let id = lab.import("SSEEdit", "4.1.5", &XEDIT);
    let offers = lab.state().offers;
    assert_eq!((offers.len(), offers[0].name), (1, "SSEEdit"));
    let folder = lab.base().join("SSEEdit");
    let wanted = plain_path(folder.to_str().unwrap());
    assert_eq!(offers[0].folder.as_deref(), Some(&*wanted));
    assert_eq!(offers[0].from, None);

    let done = lab.set_up(&id).unwrap();
    assert!(done.folder.ends_with("4.1.5"));
    let tool = lab.tool("SSEEdit");
    assert!(tool.path.ends_with("SSEEdit64.exe"), "{}", tool.path);
    assert_eq!(tool.arguments, tool.suggested);
    assert!(tool.arguments.contains("{backups}"));
    assert!(lab.state().offers.is_empty());
    assert_eq!(lab.files().len(), 5);

    // Its backups go beside its versions, and never into Data.
    let target = lab.world.target();
    let path = PathBuf::from(&tool.path).canonicalize().unwrap();
    let backups = lab
        .world
        .store
        .folder_for(Some(&target), &path, "backups")
        .unwrap();
    let wanted = plain_path(folder.join(BACKUPS).to_str().unwrap());
    assert_eq!(backups, Some(wanted));
    assert!(folder.join(BACKUPS).is_dir());

    // Again it changes nothing, and off the list it comes back without a second copy.
    lab.set_up(&id).unwrap();
    lab.remove("SSEEdit");
    assert_eq!(lab.state().offers.len(), 1);
    lab.set_up(&id).unwrap();
    assert_eq!((lab.tools().len(), lab.files().len()), (1, 5));
    // A folder that lost a program is not used again.
    lab.remove("SSEEdit");
    fs::write(&path, "broken").unwrap();
    assert!(lab.set_up(&id).unwrap().folder.ends_with("4.1.5 (2)"));
}

#[test]
fn a_tool_that_the_user_added_is_left_alone() {
    let mut lab = Lab::new();
    let own = lab.root().join("Mine");
    fs::create_dir(&own).unwrap();
    fs::write(own.join("SSEEdit.exe"), "mine").unwrap();
    let add = LaunchAction::AddTool {};
    let picked = own.join("SSEEdit.exe");
    lab.world.store.launcher(None, add, Some(&picked)).unwrap();
    let id = lab.import("SSEEdit", "4.1.5", &XEDIT);
    let state = lab.state();
    assert!(state.offers.is_empty() && state.lacks.is_empty());
    assert_eq!(lab.set_up(&id).unwrap_err().code, "TOOL_THERE");
    let tool = lab.tool("SSEEdit");
    assert!(!tool.arguments.contains("{backups}"));
    assert!(lab.world.store.tool_folders(&tool.id).unwrap().is_none());
    assert!(!lab.base().exists());
}

#[test]
fn places_where_these_tools_do_not_work_are_refused() {
    let mut lab = Lab::new();
    let id = lab.import("DynDOLOD", "3", &LODS);
    let root = lab.root();
    for folder in [
        "Drive/SteamApps/common",
        "Drive/MO2/mods",
        "Skyrim Special Edition/Data",
    ] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    fs::write(root.join("Drive/MO2/ModOrganizer.ini"), "").unwrap();
    for (folder, reason) in [
        ("Drive/Users", "your user folder"),
        ("Drive/SteamApps/common", "Steam"),
        ("Drive/MO2/mods", "mod manager"),
        ("Skyrim Special Edition", "the game"),
        ("Skyrim Special Edition/Data", "the game"),
        ("local.library", "library"),
    ] {
        let picked = root.join(folder);
        let store = &mut lab.world.store;
        let error = store
            .set_up_program(&id, Some(&picked), &lab.places, |_| true)
            .unwrap_err();
        assert_eq!(error.code, "TOOL_PLACE", "{folder}");
        assert!(error.message.contains(reason), "{}", error.message);
        assert!(!picked.join(FOLDER).exists());
    }
    // The usual place can be such a folder, and then the user has to choose.
    lab.places.programs = Some(root.join("Drive/Users").join(FOLDER));
    assert_eq!(lab.state().offers[0].folder, None);
    assert_eq!(lab.set_up(&id).unwrap_err().code, "TOOL_PLACE");
    fs::create_dir(root.join("Tools")).unwrap();
    let store = &mut lab.world.store;
    store
        .set_up_program(&id, Some(&root.join("Tools")), &lab.places, |_| true)
        .unwrap();
    assert!(root.join("Tools").join(FOLDER).join("DynDOLOD/3").is_dir());
    // The next one goes there as well.
    lab.import("SSEEdit", "4.1.5", &XEDIT);
    let folder = lab.state().offers[0].folder.clone().unwrap();
    assert!(Path::new(&folder).starts_with(plain_path(root.join("Tools").to_str().unwrap())));
}

#[test]
fn a_stopped_set_up_leaves_nothing_and_a_damaged_file_is_repaired() {
    let mut lab = Lab::new();
    let id = lab.import("SSEEdit", "4.1.5", &XEDIT);
    for stop in 1..=5 {
        let mut left = stop;
        let store = &mut lab.world.store;
        let stopped = store.set_up_program(&id, None, &lab.places, |_| {
            left -= 1;
            left > 0
        });
        assert_eq!(stopped.unwrap_err().code, "CANCELLED", "{stop}");
        assert!(lab.tools().is_empty() && lab.files().is_empty(), "{stop}");
    }
    // Atrium was killed in the middle.
    let stage = lab.base().join("SSEEdit").join(".atrium-abc");
    fs::create_dir(&stage).unwrap();
    fs::write(stage.join("half"), "x").unwrap();
    let library = lab.world.store.1.clone();
    let mut book = Book::read(&library);
    book.stages.insert(stage.clone());
    // Never anything else, whatever the file says.
    let other = lab.root().join("Drive/Users");
    book.stages.insert(other.clone());
    book.write(&library).unwrap();
    lab.state();
    assert!(!stage.exists() && other.exists());
    assert!(Book::read(&library).stages.is_empty());

    let files = lab.world.store.list_files(&id).unwrap();
    for file in &files[..2] {
        let blob = object(&library, &file.digest, false).unwrap();
        fs::remove_file(&blob).unwrap();
    }
    lab.set_up(&id).unwrap();
    assert_eq!(lab.files().len(), 5);
    // Without its archive too, it cannot be repaired.
    let id = lab.import("DynDOLOD", "3", &LODS);
    let files = lab.world.store.list_files(&id).unwrap();
    fs::remove_file(object(&library, &files[0].digest, false).unwrap()).unwrap();
    fs::remove_dir_all(library.join("archives")).unwrap();
    assert_eq!(lab.set_up(&id).unwrap_err().code, "DAMAGED_PROGRAM");
    assert_eq!((lab.files().len(), lab.tools().len()), (5, 1));
}

#[test]
fn a_new_version_gets_its_own_folder_and_what_the_documentation_lets_it_have() {
    let mut lab = Lab::new();
    let first = lab.import("DynDOLOD", "3.1", &LODS);
    lab.set_up(&first).unwrap();
    let names: Vec<_> = lab.tools().into_iter().map(|tool| tool.name).collect();
    assert_eq!(names, ["TexGen", "DynDOLOD"]);
    let old = lab.base().join("DynDOLOD/3.1");
    let scripts = old.join("Edit Scripts/DynDOLOD");
    fs::write(scripts.join("Presets/Mine.ini"), "mine").unwrap();
    fs::write(scripts.join("Presets/High.ini"), "changed").unwrap();
    fs::write(scripts.join("DynDOLOD_SSE.ini"), "a=2").unwrap();
    fs::write(scripts.join("TexGen_SSE.ini"), "b=2").unwrap();
    fs::write(scripts.join("Cache.txt"), "own").unwrap();
    let id = lab.tool("DynDOLOD").id;
    let action = LaunchAction::RenameTool {
        id,
        name: "My LOD".into(),
    };
    lab.world.store.launcher(None, action, None).unwrap();

    let mut files = LODS.to_vec();
    files[0].1 = b"dyn 2";
    files[3].1 = b"b=1\nnew=1";
    let second = lab.import("DynDOLOD", "3.2", &files);
    let offers = lab.state().offers;
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].from.as_deref(), Some("3.1"));
    let done = lab.set_up(&second).unwrap();
    // The new version has other settings for TexGen, and a preset of its own.
    let left = [
        "Edit Scripts/DynDOLOD/Presets/High.ini",
        "Edit Scripts/DynDOLOD/TexGen_SSE.ini",
    ];
    assert_eq!(done.left, left);
    let new = lab.base().join("DynDOLOD/3.2/Edit Scripts/DynDOLOD");
    let read = |name: &str| fs::read_to_string(new.join(name)).unwrap();
    assert_eq!(read("Presets/Mine.ini"), "mine");
    assert_eq!(read("Presets/High.ini"), "high");
    assert_eq!(read("DynDOLOD_SSE.ini"), "a=2");
    assert_eq!(read("TexGen_SSE.ini"), "b=1\nnew=1");
    assert!(!new.join("Cache.txt").exists());
    assert!(old.join("DynDOLODx64.exe").exists());
    let tools = lab.tools();
    assert_eq!(tools.len(), 2);
    assert!(tools.iter().all(|tool| tool.path.contains("3.2")));
    assert_eq!(tools[1].name, "My LOD");
    // The page only offers what is newer.
    let offers = lab.state().offers;
    assert_eq!(offers[0].version, "3.1");
    assert_eq!(offers[0].from.as_deref(), Some("3.2"));
}

#[test]
fn folders_go_only_with_the_last_tool_and_with_all_that_the_user_saw() {
    let mut lab = Lab::new();
    let id = lab.import("DynDOLOD", "3", &LODS);
    lab.set_up(&id).unwrap();
    let folder = lab.base().join("DynDOLOD/3");
    let (texgen, lod) = (lab.tool("TexGen").id, lab.tool("DynDOLOD").id);
    assert!(lab.world.store.tool_folders(&texgen).unwrap().is_none());
    lab.remove("TexGen");
    fs::create_dir(folder.join("Logs")).unwrap();
    fs::write(folder.join("Logs/a.log"), "log").unwrap();
    let all = lab.world.store.tool_folders(&lod).unwrap().unwrap();
    assert_eq!((all.folders.len(), all.files.len()), (1, 1));
    assert!(all.files[0].ends_with("a.log"));

    let drop = |lab: &mut Lab, folders: &[String], files: &[String]| {
        let store = &mut lab.world.store;
        store.delete_tool_folders(folders, files)
    };
    let error = drop(&mut lab, &all.folders, &all.files).unwrap_err();
    assert_eq!(error.code, "TOOL_FOLDER_USED");
    lab.remove("DynDOLOD");
    let error = drop(&mut lab, &all.folders, &[]).unwrap_err();
    assert_eq!(error.code, "TOOL_FOLDER_CHANGED");
    // A folder that is not from Atrium is nothing to delete.
    let other = lab.root().join("Drive/Users");
    let name = plain_path(other.to_str().unwrap());
    drop(&mut lab, &[name], &[]).unwrap();
    assert!(other.exists() && folder.exists());
    let output = lab.base().join("Output/default");
    fs::create_dir_all(&output).unwrap();
    drop(&mut lab, &all.folders, &all.files).unwrap();
    assert!(!folder.exists() && output.exists());
    assert!(Book::read(&lab.world.store.1).folders.is_empty());
}

#[test]
fn texgen_and_its_output_come_before_dyndolod() {
    let mut lab = Lab::new();
    let id = lab.import("DynDOLOD", "3", &LODS);
    lab.set_up(&id).unwrap();
    lab.places.lacks = vec!["dotnet"];
    assert_eq!(lab.lacks("TexGen"), ["dotnet"]);
    let all = ["dotnet", "resources", "dll", "texgen"];
    assert_eq!(lab.lacks("DynDOLOD"), all);
    lab.places.lacks.clear();
    lab.world
        .add("DynDOLOD Resources SE", &[("meshes/a.nif", b"a")]);
    lab.world
        .add("Some DLL", &[("SKSE/Plugins/DynDOLOD.dll", b"dll")]);
    assert_eq!(lab.lacks("DynDOLOD"), ["texgen"]);

    // Both write outside the library, and what they write becomes a mod.
    let tool = PathBuf::from(lab.tool("TexGen").path);
    let target = lab.world.target();
    let run = |lab: &mut Lab, files: &[(&str, &[u8])]| {
        let store = &lab.world.store;
        let started = store.begin_run(false, "TexGen", &tool, Some(&target), &lab.places);
        let started = started.unwrap();
        let folder = lab.base().join("Output/default/texgen_output");
        assert!(folder.is_dir());
        for (path, bytes) in files {
            let path = folder.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        store.finish_run(started, None).unwrap()
    };
    let event = run(&mut lab, &[("TexGen_Output/textures/a.dds", b"one")]);
    let target = lab.world.target();
    let store = &mut lab.world.store;
    let output = store.capture_output(event.id, &target, &lab.places, |_| true);
    assert_eq!(output.unwrap().made, Took::Added);
    lab.world.saved();
    let view = lab.world.store.execute(crate::Action::Load).unwrap();
    let made = view.profiles[0].rows.last().unwrap().variant_id.clone();
    let files = lab.world.store.list_files(&made).unwrap();
    assert_eq!(files[0].path, "textures/a.dds");

    assert_eq!(lab.lacks("DynDOLOD"), ["deploy"]);
    let texgen = lab.tool("TexGen").id;
    assert_eq!(lab.state().old.get(&texgen), Some(&made));
    lab.world.rows = view.profiles[0].rows.clone();
    lab.world.rows.last_mut().unwrap().enabled = false;
    lab.world.save();
    assert_eq!(lab.lacks("DynDOLOD"), ["texgen"]);
    assert!(lab.state().old.is_empty());
}

#[test]
fn an_archive_that_texgen_made_of_its_output_is_taken_too() {
    let mut lab = Lab::new();
    let id = lab.import("DynDOLOD", "3", &LODS);
    lab.set_up(&id).unwrap();
    let tool = PathBuf::from(lab.tool("TexGen").path);
    let target = lab.world.target();
    let store = &lab.world.store;
    let run = store.begin_run(false, "TexGen", &tool, Some(&target), &lab.places);
    let files: [(&str, &[u8]); 2] = [
        ("TexGen_Output/textures/a.dds", b"one"),
        ("TexGen_Output/textures/b.dds", b"two"),
    ];
    let zip = lab.world.zip("TexGen_Output", &files);
    let folder = lab.base().join("Output/default/texgen_output");
    fs::copy(zip, folder.join("TexGen_Output.zip")).unwrap();
    let event = lab.world.store.finish_run(run.unwrap(), None).unwrap();
    let store = &mut lab.world.store;
    let output = store.capture_output(event.id, &target, &lab.places, |_| true);
    assert_eq!(output.unwrap().made, Took::Added);
    let view = lab.world.store.execute(crate::Action::Load).unwrap();
    let made = &view.profiles[0].rows.last().unwrap().variant_id;
    let files = lab.world.store.list_files(made).unwrap();
    let paths: Vec<_> = files.into_iter().map(|file| file.path).collect();
    assert_eq!(paths, ["textures/a.dds", "textures/b.dds"]);
}

#[test]
fn the_runtimes_are_found_where_windows_has_them() {
    let dir = tempfile::tempdir().unwrap();
    let (windows, files) = (dir.path().join("Windows"), dir.path().join("Files"));
    let look = |arm| runtimes(&windows, &files, arm);
    assert_eq!(look(false), ["visual", "dotnet"]);
    fs::create_dir_all(windows.join("System32")).unwrap();
    for file in ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll"] {
        assert_eq!(look(false)[0], "visual");
        fs::write(windows.join("System32").join(file), "").unwrap();
    }
    let shared = "dotnet/shared/Microsoft.WindowsDesktop.App";
    fs::create_dir_all(files.join(shared).join("8.0.1")).unwrap();
    assert_eq!(look(false), ["dotnet"]);
    fs::create_dir_all(files.join(shared).join("10.0.1")).unwrap();
    assert_eq!(look(false), [""; 0]);
    assert_eq!(look(true), ["dotnet"]);
}
