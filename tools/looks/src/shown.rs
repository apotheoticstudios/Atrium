//! The figures of shapes, for a window. It asks for those on its screen, and for the one that it turns around.
use crate::files::Files;
use crate::form::Form;
use crate::rules::{Sex, in_parallel};
use crate::size::{Body, Ends};
use crate::{check, presets, shapes};
use atrium_plugins::Data;
use serde::{Deserialize, Serialize};
use shared::project::Preset;
use std::io;
use std::path::Path;

#[derive(Deserialize)]
pub struct Ask {
    name: String,
    sex: Sex,
    /// The one of `choices`, since several bodies can have a preset with this name.
    file: String,
    /// From 0 to 100 as in the game. Without one it is somebody heavy, as BodySlide shows it.
    weight: Option<f32>,
}

/// Nothing if the shape is for another body, or not there any more.
#[derive(Default, Serialize)]
pub struct Shown {
    /// As `Figure::picture` says it.
    #[serde(skip_serializing_if = "Option::is_none")]
    picture: Option<String>,
    /// As `Figure::model` says it.
    #[serde(skip_serializing_if = "Option::is_none")]
    model: Option<[String; 3]>,
    /// The outline at each height, for a plain dummy. This is for a body that no figure can be made of.
    #[serde(skip_serializing_if = "Option::is_none")]
    form: Option<Form>,
}

/// In the order of `asks`. Each has its model if somebody `turns` it, or else its picture.
pub fn shown(data: &Data, asks: &[Ask], turns: bool) -> io::Result<Vec<Shown>> {
    let files = Files::read(data)?;
    let project = check::bodyslide(data)?;
    let all = presets::of_obody(&project);
    let read = |sex| -> io::Result<_> {
        if asks.iter().all(|ask| ask.sex != sex) {
            return Ok(None);
        }
        let Some(mut body) = Body::read(&files, sex)? else {
            return Ok(None);
        };
        let usual = shapes::Body::read(&project, sex)?;
        // Several if nobody can tell which body it is.
        if let [start] = &usual.starts[..] {
            body.without_shape(start, &usual.built(&Vec::new()));
        }
        Ok(Some((body, usual, Ends::read(&files, sex)?)))
    };
    let bodies = [read(Sex::Female)?, read(Sex::Male)?];
    Ok(in_parallel(asks, |ask| {
        let Some((body, usual, ends)) = &bodies[ask.sex as usize] else {
            return Shown::default();
        };
        let file = Path::new(&ask.file).file_name();
        let is_it = |one: &&&Preset| {
            one.name == ask.name && presets::sex(one) == ask.sex && one.file.file_name() == file
        };
        let values = all.iter().find(is_it);
        let values = values.and_then(|one| shapes::values(data, one).ok());
        let Some(sliders) = values.map(|values| usual.changes(values)) else {
            return Shown::default();
        };
        let weight = ask.weight.unwrap_or(100.).clamp(0., 100.) / 100.;
        let figure = body.figure(&sliders, ends, weight);
        let form = || body.form(&sliders, weight);
        Shown {
            form: figure.is_none().then(form).flatten(),
            model: figure.as_ref().filter(|_| turns).map(|one| one.model()),
            picture: figure.filter(|_| !turns).map(|one| one.picture()),
        }
    }))
}
