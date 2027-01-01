//! What the page can ask of the library besides the commands that have a function of their own.
//! The desktop and the test bridge both answer from here.
//!
//! No request has a path in it that leads out of the library. A folder or file that the user
//! picked in a dialog of the system comes in the `Context`.
use crate::{
    backups, clothing,
    events::EventQuery,
    folders::{Edited, Keep},
    handover::IniChange,
    history::Moment,
    launcher::{self, SteamPage},
    library,
    lists::Format,
    logs, looks,
    mod_settings::{self, InSaves, ModChange},
    needs::Need,
    organize::{ModEdit, Section},
    outfits,
    path_key::plain_path,
    people::{People, Said},
    report::{self, Part},
    runs::{Capture, Places, Seen, Verdict},
    saves,
    search::Answer,
    update, Failure, Inspect, Progress, Result, Store, Target,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Debug, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Request {
    // What happened.
    Events {
        query: EventQuery,
    },
    /// The files that an event changed.
    EventFiles {
        id: i64,
        #[serde(default)]
        search: String,
        #[serde(default)]
        offset: usize,
        limit: usize,
    },
    /// Notes what changed while nothing ran that Atrium started.
    LookOutside,
    /// Everything that ever happened to a file.
    FileHistory {
        path: String,
    },
    SetNote {
        id: i64,
        text: String,
    },
    /// Whether Atrium's own log has every step in it. That lasts until Atrium quits.
    DetailedLog {
        on: bool,
    },
    CompareProfiles {
        from: Moment,
        to: Moment,
    },
    RestoreProfile {
        target: Target,
        moment: Moment,
    },

    // Runs of Skyrim and of tools.
    OpenRuns,
    RunReport {
        id: i64,
    },
    RunText {
        id: i64,
        file: String,
    },
    TextChange {
        id: i64,
        path: String,
    },
    SetVerdict {
        id: i64,
        verdict: Option<Verdict>,
    },
    /// Updates the mod with the output of a tool after a run of it.
    CaptureOutput {
        event: i64,
        target: Target,
    },
    /// Turns files that a tool wrote into a mod.
    Capture {
        capture: Capture,
        target: Option<Target>,
    },

    // Finding out what is wrong.
    Problems {
        target: Target,
    },
    Silence {
        target: Target,
        key: String,
        silent: bool,
    },
    ExplainMod {
        target: Target,
        variant_id: String,
    },
    Verify,
    CheckGameFiles,
    BeginSearch {
        target: Target,
        suspects: Option<Vec<String>>,
    },
    Searches,
    AnswerSearch {
        trial: String,
        answer: Answer,
    },
    EndSearch {
        trial: String,
    },
    /// Whether Atrium writes a file about each solved problem, and how many wait.
    Solved,
    CollectSolved {
        on: bool,
    },
    /// The desktop opens the folder that this answers.
    SolvedFolder,
    /// The user pressed the buttons of these entries of the page Problems.
    Helped {
        id: String,
        keys: Vec<String>,
    },
    /// Without a run, the report is about the last start of Skyrim.
    Report {
        target: Target,
        run: Option<i64>,
    },
    /// Takes the parts that the user saw and did not remove.
    SaveReport {
        parts: Vec<Part>,
    },

    // Keeping order.
    ModDetails,
    Contents,
    EditMods {
        edit: ModEdit,
    },
    /// What each mod needs from others, as the user and its page on Nexus Mods say.
    Needs,
    /// The bodies in the library, by their versions.
    Bodies,
    /// Replaces what the user says about one mod.
    SetNeeds {
        mod_id: String,
        needs: Vec<Need>,
    },
    /// Pairs of mods that do not work together.
    Clashes,
    /// Says that two mods do not work together, or takes that back.
    SetClash {
        one: String,
        other: String,
        on: bool,
    },
    /// The mod list as text, to copy it.
    ListText {
        target: Target,
        format: Format,
    },
    /// The same in a new file. Answers true once it is there.
    SaveList {
        target: Target,
        format: Format,
    },
    Sections {
        profile_id: String,
    },
    SetSections {
        target: Target,
        sections: Vec<Section>,
    },

    // Settings and saves of a profile.
    IniSettings {
        target: Target,
    },
    SetIni {
        target: Target,
        changes: Vec<IniChange>,
    },
    /// Whether SSE Display Tweaks has a size of its own, which can win over that of Atrium.
    TweaksSize {
        profile_id: String,
    },
    ModSettings {
        target: Target,
    },
    /// What another profile has there.
    OtherSettings {
        profile_id: String,
    },
    SetModSettings {
        target: Target,
        changes: Vec<ModChange>,
    },
    SetInSaves {
        target: Target,
        change: InSaves,
    },
    /// Makes a mod of the changed settings.
    SaveModSettings {
        target: Target,
    },
    Outfits {
        target: Target,
        answers: outfits::Answers,
    },
    /// The outfit with this mesh in 3D, as the next build makes it.
    OutfitModel {
        target: Target,
        answers: outfits::Answers,
        mesh: String,
    },
    /// What these shapes look like, each a body and a preset: small pictures, or models if somebody `turns` them.
    OutfitFigures {
        target: Target,
        answers: outfits::Answers,
        shapes: Vec<[String; 2]>,
        turns: bool,
    },
    /// What the outfits are called in the game, by their meshes.
    OutfitNames {
        target: Target,
    },
    /// Builds what has changed. `KeepOutfits` then makes a mod of it. With `body_slide` the desktop
    /// asks whether that may start, for the outfits that nothing else can build.
    BuildOutfits {
        target: Target,
        answers: outfits::Answers,
        #[serde(default)]
        body_slide: bool,
    },
    KeepOutfits {
        target: Target,
    },
    /// Puts the build before the last one back.
    LastOutfits {
        target: Target,
    },
    /// Makes the results again that are out of date, with the lists that the profile has.
    Update {
        target: Target,
        outfits: update::Build,
    },
    /// Who wears what with these rules. It changes nothing.
    Clothing {
        target: Target,
        rules: clothing::Rules,
    },
    /// Pictures of outfits and pieces by their IDs, or of pieces with a `|` in between.
    ClothingPictures {
        target: Target,
        things: Vec<String>,
    },
    /// One of these things in 3D, as men or women wear it.
    ClothingModel {
        target: Target,
        thing: String,
        woman: bool,
    },
    /// Makes a mod of the rules.
    KeepClothing {
        target: Target,
        rules: clothing::Rules,
    },
    /// Who gets which shape, skin and paint with these rules. It changes nothing.
    Looks {
        target: Target,
        rules: looks::Rules,
    },
    /// Pictures of tattoos by their textures.
    TattooPictures {
        target: Target,
        textures: Vec<String>,
    },
    /// What these shapes look like on the installed body: small pictures, or models if somebody `turns` them.
    ShapeFigures {
        target: Target,
        shapes: Vec<looks::Shape>,
        turns: bool,
    },
    /// What the looks did when Skyrim ran last.
    LooksPlayed,
    /// `female` or `male`, as the own character is in the newest save. Nothing without one.
    OwnSex {
        target: Target,
    },
    /// The same for the clothes.
    ClothingPlayed,
    /// Makes a mod of the rules.
    KeepLooks {
        target: Target,
        rules: looks::Rules,
    },
    /// Why this NPC wears what they wear and looks as they do.
    Person {
        target: Target,
        id: String,
    },
    /// These NPCs stay as they are, whatever the rules for clothes and looks say.
    NeverChange {
        profile_id: String,
        ids: Vec<String>,
        on: bool,
    },
    /// The rules are also about those who can follow the player.
    FollowersToo {
        profile_id: String,
        on: bool,
    },
    /// What somebody is, by all their records, if the user knows it better than the programs.
    TagPeople {
        profile_id: String,
        ids: Vec<String>,
        said: Said,
    },
    /// All of these at once, to take changes back.
    SetPeople {
        profile_id: String,
        people: People,
    },
    OwnSaves {
        profile_id: String,
    },
    SetOwnSaves {
        target: Target,
        own: bool,
    },
    NeededBySave {
        target: Target,
        file: String,
    },
    RemoveSaves {
        target: Target,
        files: Vec<String>,
    },
    CopySaves {
        from: Target,
        files: Vec<String>,
        to: Target,
    },

    // The library itself.
    LibraryFolder,
    /// The desktop opens the folder that this answers.
    ProfileFolder {
        id: String,
    },
    /// The same for a version of a mod.
    ModFolder {
        id: String,
    },
    /// Turns changed files in the folder `Mods` into a mod, or puts the original ones back.
    SettleEdited {
        files: Vec<Edited>,
        keep: Option<Keep>,
    },

    // Tools that are not in Data, such as SSEEdit.
    /// What can be set up, and what these tools lack in a profile.
    Programs {
        target: Target,
    },
    /// Gives one a folder of its own. With `choose`, the user says where.
    SetUpProgram {
        id: String,
        choose: bool,
    },
    /// The folders that Atrium made for a tool in the list, if it is the last that needs them.
    ToolFolders {
        id: String,
    },
    /// `files` are those that the user knows about.
    DeleteToolFolders {
        folders: Vec<String>,
        files: Vec<String>,
    },
    /// The desktop opens the page of Microsoft that this answers.
    RuntimePage {
        dotnet: bool,
    },
    /// Atrium has to start again afterwards.
    MoveLibrary,
    Backups,
    MakeBackup,
    /// The next start of Atrium puts it in place.
    RestoreBackup {
        name: String,
    },
    LookAtManager,
    /// Uses the folder that `LookAtManager` looked at.
    BringOver {
        profiles: Vec<String>,
    },

    // The version of Skyrim.
    GameVersion,
    /// Which mods of a profile do not go with a version.
    CheckVersion {
        target: Target,
        version: String,
    },
    /// How far Steam is with the files of a version.
    VersionDownload {
        version: String,
    },
    /// Has Steam download what is not there yet.
    DownloadVersion {
        version: String,
    },
    /// Puts the files that Steam downloaded into the game.
    ChangeVersion {
        version: String,
    },
    /// With `anyway`, also if files of the game changed since.
    ChangeBack {
        anyway: bool,
    },
    DeleteOldVersion,
    /// The desktop opens the link that this and the next one answer.
    UpdateVersion,
    OpenSteam {
        page: SteamPage,
    },

    Collections,
    Collection {
        id: String,
    },
    /// What the user wants of each collection. `RunAction` changes that.
    CollectionInstalls,
    SetCollected {
        id: String,
        position: usize,
        version: Option<String>,
    },
    /// Out of one profile, or out of all of them.
    RemoveCollection {
        id: String,
        profile: Option<String>,
    },

    IgnoreUpdate {
        variant_id: String,
        ignore: bool,
    },
}

/// What the dialog before a request asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    Folder(&'static str),
    /// The name that it starts with. Its ending is the only one to choose.
    NewFile(&'static str),
}
impl Request {
    pub fn pick(&self) -> Option<Pick> {
        match self {
            Self::MoveLibrary => Some(Pick::Folder("Move the library into this folder")),
            Self::LookAtManager => Some(Pick::Folder(
                "Select the folder of a Mod Organizer 2 instance, or the staging folder of Vortex",
            )),
            Self::SetUpProgram { choose: true, .. } => {
                Some(Pick::Folder("Choose where the folder “Atrium Tools” goes"))
            }
            Self::SaveReport { .. } => Some(Pick::NewFile("Atrium report.zip")),
            Self::SaveList { format, .. } => Some(Pick::NewFile(format.file())),
            _ => None,
        }
    }
    /// It reports its progress, and only one of these goes on at a time.
    pub fn is_long(&self) -> bool {
        matches!(
            self,
            Self::Verify
                | Self::Capture { .. }
                | Self::CaptureOutput { .. }
                | Self::BuildOutfits { .. }
                | Self::KeepOutfits { .. }
                | Self::LastOutfits { .. }
                | Self::Update { .. }
                | Self::KeepClothing { .. }
                | Self::KeepLooks { .. }
                | Self::MoveLibrary
                | Self::SetUpProgram { .. }
                | Self::SettleEdited { .. }
                | Self::BringOver { .. }
                | Self::ChangeVersion { .. }
                | Self::ChangeBack { .. }
        )
    }
    /// The titles of the windows that ask for it, for the tools for outfits, clothing, looks and
    /// settings. What these ask for waits for whatever else Atrium does, and then goes on.
    pub fn windows(&self) -> &'static [&'static str] {
        match self {
            Self::ModSettings { .. }
            | Self::OtherSettings { .. }
            | Self::SetModSettings { .. }
            | Self::SetInSaves { .. }
            | Self::SaveModSettings { .. } => &["Mod settings"],
            Self::Outfits { .. }
            | Self::OutfitModel { .. }
            | Self::OutfitFigures { .. }
            | Self::BuildOutfits { .. }
            | Self::KeepOutfits { .. }
            | Self::LastOutfits { .. } => &["Outfit builder"],
            Self::Clothing { .. }
            | Self::ClothingPictures { .. }
            | Self::ClothingModel { .. }
            | Self::OutfitNames { .. }
            | Self::KeepClothing { .. } => &["NPC clothing"],
            Self::Looks { .. }
            | Self::TattooPictures { .. }
            | Self::ShapeFigures { .. }
            | Self::KeepLooks { .. } => &["NPC looks"],
            Self::Person { .. } => &["NPC clothing", "NPC looks"],
            // A deploy brings what these tools made up to date.
            Self::Update { .. } => &["Deploy"],
            _ => &[],
        }
    }
    /// It builds outfits, which reads the deployed files for minutes.
    pub fn builds(&self) -> bool {
        matches!(self, Self::BuildOutfits { .. } | Self::Update { .. })
    }
    /// It starts BodySlide.
    pub fn starts_program(&self) -> bool {
        let yes = update::Build::BodySlide;
        matches!(self, Self::BuildOutfits { body_slide, .. } if *body_slide)
            || matches!(self, Self::Update { outfits, .. } if *outfits == yes)
    }
    /// The answer is a folder to show in Explorer or Finder.
    pub fn opens_folder(&self) -> bool {
        matches!(
            self,
            Self::ProfileFolder { .. } | Self::ModFolder { .. } | Self::SolvedFolder
        )
    }
    /// The answer is a link into Steam or to a page of Microsoft.
    pub fn opens_link(&self) -> bool {
        matches!(
            self,
            Self::UpdateVersion | Self::OpenSteam { .. } | Self::RuntimePage { .. }
        )
    }
}

#[derive(Default)]
pub struct Context<'a> {
    pub places: Places,
    pub picked: Option<&'a Path>,
    /// Texts that must never be in a report.
    pub secrets: &'a [&'a str],
}

#[derive(Serialize)]
struct OpenRun {
    id: i64,
    game: bool,
    subject: String,
    hung: bool,
    processes: Vec<Seen>,
    awaited: bool,
}

impl Store {
    /// The program from a mod that a request starts. The desktop asks the user about it first and
    /// hands it back as `picked`.
    pub fn program_of(&self, request: &Request) -> Result<Option<PathBuf>> {
        match request {
            Request::BuildOutfits { target, .. } | Request::Update { target, .. }
                if request.starts_program() =>
            {
                self.outfits_start(target).map(Some)
            }
            _ => Ok(None),
        }
    }
    pub fn answer(
        &mut self,
        request: Request,
        context: &Context,
        mut progress: impl FnMut(Progress) -> bool,
    ) -> Result<Value> {
        let places = &context.places;
        let picked = || {
            let none = Failure::new("NO_PICK", "Choose a folder or file first.");
            context.picked.ok_or(none)
        };
        Ok(match request {
            Request::Events { query } => json!(self.2.list(&query)?),
            Request::EventFiles {
                id,
                search,
                offset,
                limit,
            } => json!(self.2.files(id, &search, offset, limit)?),
            Request::LookOutside => json!(self.look_outside(places)?),
            Request::FileHistory { path } => json!(self.2.file_history(&path)?),
            Request::SetNote { id, text } => json!(self.2.set_note(id, &text)?),
            Request::DetailedLog { on } => {
                logs::set_detailed(on);
                Value::Null
            }
            Request::CompareProfiles { from, to } => json!(self.compare_profiles(&from, &to)?),
            Request::RestoreProfile { target, moment } => {
                json!(self.restore_profile(target, &moment)?)
            }

            Request::OpenRuns => {
                let runs = self.open_runs()?.into_iter().map(|run| OpenRun {
                    id: run.id,
                    game: run.game,
                    subject: run.subject,
                    hung: run.hung,
                    processes: run.processes,
                    awaited: run.awaited,
                });
                json!(runs.collect::<Vec<_>>())
            }
            Request::RunReport { id } => json!(self.run_report(id)?),
            Request::RunText { id, file } => json!(self.run_text(id, &file)?),
            Request::TextChange { id, path } => json!(self.text_change(id, &path)?),
            Request::SetVerdict { id, verdict } => json!(self.set_verdict(id, verdict)?),
            Request::CaptureOutput { event, target } => {
                json!(self.capture_output(event, &target, places, progress)?)
            }
            Request::Capture { capture, target } => {
                json!(self.capture(&capture, target.as_ref(), places, progress)?)
            }

            Request::Problems { target } => {
                // Atrium asks for them by itself, so everything else goes first.
                let mut go_on = |now| library::is_idle() && progress(now);
                let problems = self.problems(&target, places, &mut go_on)?;
                self.note_problems(&target.id, &problems);
                json!(problems)
            }
            Request::Silence {
                target,
                key,
                silent,
            } => json!(self.silence(&target, &key, silent)?),
            Request::ExplainMod { target, variant_id } => {
                json!(self.explain_mod(&target, &variant_id)?)
            }
            Request::Verify => json!(self.verify(progress)?),
            Request::CheckGameFiles => json!(self.check_game_files()?),
            Request::BeginSearch { target, suspects } => {
                json!(self.begin_search(&target, suspects)?)
            }
            Request::Searches => json!(self.searches()?),
            Request::AnswerSearch { trial, answer } => json!(self.answer_search(&trial, answer)?),
            Request::EndSearch { trial } => json!(self.end_search(&trial)?),
            Request::Solved => json!(self.solved()),
            Request::CollectSolved { on } => json!(self.collect_solved(on)?),
            Request::SolvedFolder => json!(plain_path(&self.open_solved()?.to_string_lossy())),
            Request::Helped { id, keys } => json!(self.helped(&id, &keys)),
            Request::Report { target, run } => {
                json!(self.report(&target, places, run, context.secrets)?)
            }
            Request::SaveReport { parts } => json!(report::save(&parts, picked()?)?),

            Request::ModDetails => json!(self.mod_details()?),
            Request::Contents => json!(self.contents()?),
            Request::EditMods { edit } => json!(self.edit_mods(&edit)?),
            Request::Needs => json!(self.needs()?),
            Request::Bodies => json!(self.bodies()?),
            Request::SetNeeds { mod_id, needs } => json!(self.set_needs(&mod_id, &needs)?),
            Request::Clashes => json!(self.clashes()?),
            Request::SetClash { one, other, on } => json!(self.set_clash(&one, &other, on)?),
            Request::ListText { target, format } => json!(self.mod_list_as(&target, format)?),
            Request::SaveList { target, format } => {
                let list = self.mod_list_as(&target, format)?;
                let path = picked()?;
                // The dialog asked already if there is a file with this name.
                let folder = path.parent().unwrap_or(path);
                let mut file = tempfile::NamedTempFile::new_in(folder)?;
                file.write_all(list.as_bytes())?;
                crate::put(file, path)?;
                json!(true)
            }
            Request::Sections { profile_id } => json!(self.sections(&profile_id)?),
            Request::SetSections { target, sections } => {
                json!(self.set_sections(&target, &sections)?)
            }

            Request::IniSettings { target } => json!(self.ini_settings(&target)?),
            Request::SetIni { target, changes } => json!(self.set_ini(&target, &changes)?),
            Request::TweaksSize { profile_id } => json!(self.tweaks_size(&profile_id)?),
            Request::ModSettings { target } => {
                json!(self.mod_settings(mod_settings::PROGRAM.find(), &target, places)?)
            }
            Request::OtherSettings { profile_id } => {
                json!(self.other_settings(mod_settings::PROGRAM.find(), &profile_id)?)
            }
            Request::SetModSettings { target, changes } => {
                json!(self.set_mod_settings(mod_settings::PROGRAM.find(), &target, &changes)?)
            }
            Request::SetInSaves { target, change } => {
                let program = mod_settings::PROGRAM.find();
                json!(self.set_in_saves(program, &target, &change, &mut progress)?)
            }
            Request::SaveModSettings { target } => {
                json!(self.save_mod_settings(&target, &mut progress)?)
            }
            Request::Outfits { target, answers } => {
                json!(self.outfits(outfits::PROGRAM.find(), &target, &answers)?)
            }
            Request::OutfitModel {
                target,
                answers,
                mesh,
            } => {
                let programs = [outfits::PROGRAM, clothing::PROGRAM].map(|own| own.find());
                self.outfit_model(programs, &target, &answers, &mesh)?
            }
            Request::OutfitFigures {
                target,
                answers,
                shapes,
                turns,
            } => self.outfit_figures(outfits::PROGRAM.find(), &target, &answers, &shapes, turns)?,
            Request::OutfitNames { target } => {
                json!(self.outfit_names(clothing::PROGRAM.find(), &target)?)
            }
            Request::BuildOutfits {
                target, answers, ..
            } => {
                let program = outfits::PROGRAM.find();
                let confirmed = context.picked;
                json!(self.build_outfits(program, confirmed, &target, &answers, &mut progress)?)
            }
            Request::Update { target, outfits } => {
                let (programs, yes) = (update::programs(), context.picked);
                json!(self.update(programs, &target, outfits, yes, &mut progress)?)
            }
            Request::KeepOutfits { target } => json!(self.keep_outfits(&target, progress)?),
            Request::LastOutfits { target } => json!(self.last_outfits(&target, progress)?),
            Request::Clothing { target, rules } => {
                json!(self.clothing(clothing::PROGRAM.find(), &target, &rules)?)
            }
            Request::ClothingPictures { target, things } => {
                json!(self.clothing_pictures(clothing::PROGRAM.find(), &target, &things)?)
            }
            Request::ClothingModel {
                target,
                thing,
                woman,
            } => {
                let program = clothing::PROGRAM.find();
                self.clothing_model(program, &target, &thing, woman, None)?
            }
            Request::KeepClothing { target, rules } => {
                let program = clothing::PROGRAM.find();
                json!(self.keep_clothing(program, &target, &rules, &mut progress)?)
            }
            Request::Looks { target, rules } => {
                json!(self.looks(looks::PROGRAM.find(), &target, rules)?)
            }
            Request::TattooPictures { target, textures } => {
                json!(self.tattoo_pictures(looks::PROGRAM.find(), &target, &textures)?)
            }
            Request::ShapeFigures {
                target,
                shapes,
                turns,
            } => self.shape_figures(looks::PROGRAM.find(), &target, &shapes, turns)?,
            Request::OwnSex { target } => {
                let is_woman = saves::plays_woman(&self.1, &target.id);
                json!(is_woman.map(|is| if is { "female" } else { "male" }))
            }
            Request::LooksPlayed => json!(self.looks_played(looks::PROGRAM.find(), places)?),
            Request::ClothingPlayed => {
                json!(self.clothing_played(clothing::PROGRAM.find(), places)?)
            }
            Request::KeepLooks { target, rules } => {
                let program = looks::PROGRAM.find();
                json!(self.keep_looks(program, &target, rules, &mut progress)?)
            }
            Request::Person { target, id } => {
                let programs = [clothing::PROGRAM, looks::PROGRAM].map(|program| program.find());
                let [clothing, looks] = programs;
                json!(self.person(clothing, looks, &target, &id)?)
            }
            Request::NeverChange {
                profile_id,
                ids,
                on,
            } => json!(self.never_change(&profile_id, ids, on)?),
            Request::FollowersToo { profile_id, on } => {
                json!(self.followers_too(&profile_id, on)?)
            }
            Request::TagPeople {
                profile_id,
                ids,
                said,
            } => json!(self.tag_people(&profile_id, &ids, said)?),
            Request::SetPeople { profile_id, people } => {
                json!(self.keep_people(&profile_id, &people)?)
            }
            Request::OwnSaves { profile_id } => json!(self.has_own_saves(&profile_id)?),
            Request::SetOwnSaves { target, own } => json!(self.set_own_saves(&target, own)?),
            Request::NeededBySave { target, file } => {
                let request = Inspect {
                    target: target.clone(),
                    draft: None,
                };
                let analysis = self.inspect(request, None)?.analysis.unwrap_or_default();
                json!(self.needed_by_save(&target, &analysis, &file)?)
            }
            Request::RemoveSaves { target, files } => json!(self.remove_saves(&target, &files)?),
            Request::CopySaves { from, files, to } => json!(self.copy_saves(&from, &files, &to)?),

            Request::LibraryFolder => json!(plain_path(&self.library_folder().to_string_lossy())),
            Request::ProfileFolder { id } => json!(self.profile_folder(&id)?),
            Request::ModFolder { id } => json!(self.mod_folder(&id)?),
            Request::SettleEdited { files, keep } => {
                json!(self.settle_edited(&files, keep.as_ref(), &mut progress)?)
            }
            Request::Programs { target } => json!(self.programs(&target, places)?),
            Request::SetUpProgram { id, .. } => {
                json!(self.set_up_program(&id, context.picked, places, progress)?)
            }
            Request::ToolFolders { id } => json!(self.tool_folders(&id)?),
            Request::DeleteToolFolders { folders, files } => {
                json!(self.delete_tool_folders(&folders, &files)?)
            }
            Request::RuntimePage { dotnet } => json!(match dotnet {
                true => "https://dotnet.microsoft.com/en-us/download/dotnet/10.0",
                false => "https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist",
            }),
            Request::MoveLibrary => json!(self.move_library(picked()?, progress)?),
            Request::Backups => json!(backups::list(&self.catalogue())),
            Request::MakeBackup => json!(backups::make(&self.0, &self.catalogue(), None)?),
            Request::RestoreBackup { name } => {
                json!(backups::restore_next_time(&self.catalogue(), &name)?)
            }
            Request::LookAtManager => json!(self.look_at_manager(picked()?)?),
            Request::BringOver { profiles } => {
                json!(self.bring_over(picked()?, &profiles, progress)?)
            }

            Request::GameVersion => json!(self.version_state(places)?),
            Request::CheckVersion { target, version } => {
                json!(self.check_version(target, &version)?)
            }
            Request::VersionDownload { version } => {
                json!(self.version_download(&version, places)?)
            }
            Request::DownloadVersion { version } => {
                json!(self.download_version(&version, places, launcher::order)?)
            }
            Request::ChangeVersion { version } => {
                json!(self.change_version(&version, places, progress)?)
            }
            Request::ChangeBack { anyway } => json!(self.change_back(anyway, places, progress)?),
            Request::DeleteOldVersion => json!(self.delete_old_version()?),
            Request::UpdateVersion => json!(self.update_version(places)?),
            Request::OpenSteam { page } => json!(page.link()),

            Request::Collections => json!(self.collections()?),
            Request::Collection { id } => json!(self.collection(&id)?),
            Request::CollectionInstalls => json!(self.installs()?),
            Request::SetCollected {
                id,
                position,
                version,
            } => json!(self.set_collected(&id, position, version.as_deref())?),
            Request::RemoveCollection { id, profile } => {
                json!(match profile {
                    Some(profile) => self.leave_collection(&id, &profile)?,
                    None => self.remove_collection(&id)?,
                })
            }

            Request::IgnoreUpdate { variant_id, ignore } => {
                json!(self.ignore_update(&variant_id, ignore)?)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::tests::World;

    fn ask(store: &mut Store, request: Value) -> Result<Value> {
        let request = serde_json::from_value(request).unwrap();
        store.answer(request, &Context::default(), |_| true)
    }

    #[test]
    fn the_page_asks_in_json() {
        let mut world = World::new();
        let oak = world.add("Oak", &[("textures/a.dds", b"1")]);
        world.choose_game(&[("Data/Skyrim.esm", b"made up")]);
        let target = json!({ "id": world.target().id, "revision": world.target().revision });
        let store = &mut world.store;
        let events = ask(store, json!({ "type": "events", "query": { "limit": 5 } })).unwrap();
        let imported = events.as_array().unwrap().iter();
        let imported = imported.clone().find(|event| event["kind"] == "import");
        let id = &imported.unwrap()["id"];
        let request = json!({ "type": "setNote", "id": id, "text": "Mine" });
        assert_eq!(ask(store, request).unwrap()["note"], "Mine");
        let request = json!({ "type": "eventFiles", "id": id, "limit": 5 });
        assert!(ask(store, request).unwrap()["files"].is_array());
        // Every one of these answers for a library that has little in it.
        for request in [
            json!({ "type": "openRuns" }),
            json!({ "type": "problems", "target": target }),
            json!({ "type": "explainMod", "target": target, "variantId": oak }),
            json!({ "type": "verify" }),
            json!({ "type": "searches" }),
            json!({ "type": "report", "target": target, "run": null }),
            json!({ "type": "modDetails" }),
            json!({ "type": "contents" }),
            json!({ "type": "needs" }),
            json!({ "type": "clashes" }),
            json!({ "type": "listText", "target": target, "format": "markdown" }),
            json!({ "type": "sections", "profileId": target["id"] }),
            json!({ "type": "iniSettings", "target": target }),
            json!({ "type": "ownSaves", "profileId": target["id"] }),
            json!({ "type": "libraryFolder" }),
            json!({ "type": "makeBackup" }),
            json!({ "type": "collections" }),
            json!({ "type": "collectionInstalls" }),
        ] {
            ask(store, request.clone()).unwrap_or_else(|failure| panic!("{request}: {failure:?}"));
        }
        // A list replaces the file that the user chose in the dialog.
        let path = world.dir.path().join("list.csv");
        std::fs::write(&path, "old").unwrap();
        let request = json!({ "type": "saveList", "target": target, "format": "csv" });
        let request: Request = serde_json::from_value(request).unwrap();
        assert_eq!(request.pick(), Some(Pick::NewFile("Mod list.csv")));
        let context = Context {
            picked: Some(&path),
            ..Context::default()
        };
        let saved = store.answer(request, &context, |_| true).unwrap();
        assert_eq!(saved, true);
        assert!(std::fs::read_to_string(&path).unwrap().contains("Oak"));
        let missing = ask(store, json!({ "type": "moveLibrary" })).unwrap_err();
        assert_eq!(missing.code, "NO_PICK");
        let unknown = json!({ "type": "bringOver", "profiles": [], "folder": "C:\\" });
        assert!(serde_json::from_value::<Request>(unknown).is_err());
    }

    #[test]
    fn a_backup_comes_back_with_the_next_start() {
        let mut world = World::new();
        world.add("Oak", &[("a.dds", b"1")]);
        ask(&mut world.store, json!({ "type": "makeBackup" })).unwrap();
        world.add("Ash", &[("b.dds", b"1")]);
        let backups = ask(&mut world.store, json!({ "type": "backups" })).unwrap();
        let name = &backups[0]["name"];
        let wrong = json!({ "type": "restoreBackup", "name": "../x" });
        assert_eq!(ask(&mut world.store, wrong).unwrap_err().code, "NO_BACKUP");
        let request = json!({ "type": "restoreBackup", "name": name });
        ask(&mut world.store, request).unwrap();
        let catalogue = world.store.catalogue();
        drop(world.store);
        for _ in 0..2 {
            let mut store = Store::open(&catalogue).unwrap();
            let view = store.execute(crate::Action::Load).unwrap();
            let names: Vec<_> = view.variants.iter().map(|v| v.name.as_str()).collect();
            assert_eq!(names, ["Oak"]);
            store
                .execute(crate::Action::Compact { value: true })
                .unwrap();
        }
    }
}
