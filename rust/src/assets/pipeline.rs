use std::io;

use regex::bytes::{Captures, Regex};
use xmltree::{Element, EmitterConfig, XMLNode};

use super::{invalid, replace_once};
use crate::{
    optics::{DOF_VARIABLE, FLARE_VARIABLE, FOCUS_DISTANCES, FOCUS_WIDTHS, Focus},
    settings::Size,
};

const CLEAN: &str = "PhotoCleanCapture";
const FOVEATED_OFF: &str = "PhotoFoveatedDisabled";
const STOCK_ONLY: &[u8] = br#"<If conditionType="stage" id="PhotoCleanCapture" enabled="false" />"#;

pub fn stock_photo(data: &[u8]) -> io::Result<Vec<u8>> {
    let hidden_mesh = Regex::new(r"<DrawHiddenAreaMesh\b[^>]*?/>").unwrap();
    if hidden_mesh.find_iter(data).count() != 3 {
        return Err(invalid("Unexpected VR hidden-area meshes"));
    }
    let data = hidden_mesh.replace_all(data, |cap: &Captures| {
        [STOCK_ONLY, b"\n        ", &cap[0], b"\n      <EndIf />"].concat()
    });
    let shader = Regex::new(r#"<DrawQuadMT [^>]*context="SCREENEFFECT_VR"[^>]*/>"#).unwrap();
    let draw = shader
        .find(&data)
        .ok_or_else(|| invalid("Missing VR final composite draw"))?
        .as_bytes();
    if shader.find_iter(&data).count() != 1 {
        return Err(invalid("Ambiguous VR final composite draw"));
    }
    let alternate = replace_once(draw, b"SCREENEFFECT_VR", b"NMSPHOTO_VR")?;
    let data = replace_once(&data, draw, &guard(draw, &alternate, b"\n      "))?;

    let data = patch_stage(&data, br#"<Stage id="Combine">"#, |combine| {
        let stencil = br#"stencilMode="maskRead" stencilMask="128" stencilRef="0""#;
        let contexts = Regex::new(r"<SetContext\b[^>]*?/>").unwrap();
        let masked: Vec<_> = contexts
            .find_iter(combine)
            .map(|item| item.as_bytes())
            .filter(|context| context.windows(stencil.len()).any(|part| part == stencil))
            .collect();
        let [masked] = masked.as_slice() else {
            return Err(invalid("Unexpected stencil settings"));
        };
        let photo = replace_once(masked, stencil, br#"stencilMode="disabled""#)?;
        replace_once(combine, masked, &guard(masked, &photo, b"\n          "))
    })?;
    let data = patch_stage(&data, br#"<Stage id="VolumetricFog""#, |fog| {
        let per_eye = Regex::new(r#"(<UpdateVariable id="GroupCountX"\s+operation="set" sourceType="variable" source="FroxelSizeX" />\s*)(<UpdateVariable id="GroupCountX"\s+operation="div" value="2" />)"#).unwrap();
        if per_eye.find_iter(fog).count() != 2 {
            return Err(invalid(
                "Unexpected per-eye fog prepare and integrate dispatches",
            ));
        }
        Ok(per_eye
            .replace_all(fog, |cap: &Captures| {
                [
                    &cap[1],
                    STOCK_ONLY,
                    b"\n          ",
                    &cap[2],
                    b"\n        <EndIf />",
                ]
                .concat()
            })
            .into_owned())
    })?;
    replace_once(
        &data,
        b"</CommandQueue>",
        b"<Stage id=\"PhotoCleanCapture\" enabled=\"false\"></Stage>\n  </CommandQueue>",
    )
}

fn guard(stock: &[u8], alternate: &[u8], sep: &[u8]) -> Vec<u8> {
    [STOCK_ONLY, stock, b"<Else />", alternate, b"<EndIf />"].join(sep)
}

fn patch_stage(
    data: &[u8],
    start: &[u8],
    patch: impl FnOnce(&[u8]) -> io::Result<Vec<u8>>,
) -> io::Result<Vec<u8>> {
    let first = data
        .windows(start.len())
        .position(|part| part == start)
        .ok_or_else(|| invalid("Missing expected stock pipeline stage"))?;
    let end = data[first..]
        .windows(8)
        .position(|part| part == b"</Stage>")
        .ok_or_else(|| invalid("Unclosed stock pipeline stage"))?
        + first;
    let updated = patch(&data[first..end])?;
    Ok([&data[..first], &updated, &data[end..]].concat())
}

fn attr<'a>(node: &'a Element, name: &str) -> Option<&'a str> {
    node.attributes.get(name).map(String::as_str)
}

fn tag(node: &XMLNode, name: &str) -> bool {
    node.as_element()
        .is_some_and(|element| element.name == name)
}

fn stage<'a>(root: &'a mut Element, id: &str) -> io::Result<&'a mut Element> {
    find_stage(root, id).ok_or_else(|| invalid(format!("Missing stage {id}")))
}

fn find_stage<'a>(element: &'a mut Element, id: &str) -> Option<&'a mut Element> {
    if element.name == "Stage" && attr(element, "id") == Some(id) {
        return Some(element);
    }
    element
        .children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
        .find_map(|child| find_stage(child, id))
}

fn command(name: &str, attributes: &[(&str, &str)]) -> XMLNode {
    let mut element = Element::new(name);
    element.attributes.extend(
        attributes
            .iter()
            .map(|(key, value)| ((*key).into(), (*value).into())),
    );
    XMLNode::Element(element)
}

pub fn sized(data: &[u8], size: Size, base: bool, focus_scale: f32) -> io::Result<Vec<u8>> {
    let mut root = Element::parse(data).map_err(io::Error::other)?;
    stage(&mut root, CLEAN)?;
    let mut found_target = false;
    resize(
        &mut root,
        &size.width().to_string(),
        &size.height().to_string(),
        &mut found_target,
    );
    if !found_target {
        return Err(invalid("No render targets in stock pipeline"));
    }
    let queue = root
        .get_mut_child("CommandQueue")
        .ok_or_else(|| invalid("Missing command queue"))?;
    queue.children.push(command(
        "Stage",
        &[("id", FOVEATED_OFF), ("enabled", "false")],
    ));
    sky_inputs(&mut root)?;
    if base {
        base_output(stage(&mut root, "Combine")?)?;
    }
    if focus_scale < 1.0 {
        let expected = Focus::MODES.len() * FOCUS_DISTANCES.len() * FOCUS_WIDTHS.len();
        if scale_focus(stage(&mut root, "PostProcessResolve")?, focus_scale)? != expected {
            return Err(invalid("Unexpected number of photo focus presets"));
        }
    }
    write_pipeline(&root)
}

const DOF_MATERIAL: &str = "materials/DepthOfField.material.mbin";
const DOF_UNIFORM: &str = "gDoFParamsVec4";

fn scale_focus(commands: &mut Element, scale: f32) -> io::Result<usize> {
    let mut scaled = 0;
    for command in commands
        .children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
    {
        if command.name == "SetUniform"
            && attr(command, "material") == Some(DOF_MATERIAL)
            && attr(command, "uniform") == Some(DOF_UNIFORM)
        {
            let value = command
                .attributes
                .get_mut("a")
                .ok_or_else(|| invalid("Photo focus strength is missing"))?;
            let strength = value.parse::<f32>().map_err(io::Error::other)?;
            if !strength.is_finite() || strength < 0.0 {
                return Err(invalid("Invalid photo focus strength"));
            }
            // The native circle of confusion is measured in pixels.
            *value = (strength * scale).to_string();
            scaled += 1;
        }
    }
    Ok(scaled)
}

fn write_pipeline(root: &Element) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    root.write_with_config(
        &mut bytes,
        EmitterConfig::new().write_document_declaration(false),
    )
    .map_err(io::Error::other)?;
    Ok(bytes)
}

pub fn optical_template(vr: &[u8], desktop: &[u8]) -> io::Result<Vec<u8>> {
    let mut root = Element::parse(vr).map_err(io::Error::other)?;
    let mut desktop = Element::parse(desktop).map_err(io::Error::other)?;
    add_lens_flare(&mut root, &mut desktop)?;
    add_depth_of_field(&mut root, &mut desktop)?;
    write_pipeline(&root)
}

fn add_optical_targets(
    root: &mut Element,
    desktop: &Element,
    variable: &str,
    targets: &[&str],
) -> io::Result<()> {
    let setup = root
        .get_mut_child("Setup")
        .ok_or_else(|| invalid("Missing VR setup"))?;
    let stock = desktop
        .get_child("Setup")
        .ok_or_else(|| invalid("Missing desktop setup"))?;
    setup.children.insert(
        0,
        command(
            "PipelineVariable",
            &[("id", variable), ("defaultValue", "0")],
        ),
    );
    for &target in targets {
        let mut record = stock
            .children
            .iter()
            .find_map(|node| {
                let node = node.as_element()?;
                (node.name == "RenderTarget" && attr(node, "id") == Some(target)).then_some(node)
            })
            .ok_or_else(|| invalid(format!("Missing desktop optical target {target}")))?
            .clone();
        // The photo graph owns these buffers. The desktop uses unrelated alias
        // lifetimes, especially for the temporary bloom/DoF buffers.
        record.attributes.retain(|key, _| {
            !["shareTarget", "shareBuffer", "esramPage"]
                .iter()
                .any(|prefix| key.starts_with(prefix))
        });
        setup.children.push(XMLNode::Element(record));
    }
    Ok(())
}

fn add_depth_of_field(root: &mut Element, desktop: &mut Element) -> io::Result<()> {
    let targets = [
        "DOF_COC",
        "DOF_MAXBUF_H",
        "DOF_MAXBUF",
        "DOF_BUFF_0",
        "DOF_BLURBUF1",
    ];
    add_optical_targets(root, desktop, DOF_VARIABLE, &targets)?;
    let stock = stage(desktop, "DepthOfFieldBokehNew")?;
    let mut passes = Vec::new();
    let mut copied = 0;
    let mut taking = false;
    for item in stock.children.iter().filter_map(XMLNode::as_element) {
        if item.name == "BeginTarget" {
            taking =
                attr(item, "target").is_some_and(|id| targets.contains(&id) || id == "HDRBUF_1");
            copied += usize::from(taking);
        }
        if taking {
            let mut item = item.clone();
            item.attributes.shift_remove("compute");
            if let Some(source) = item.attributes.get_mut("sourceRT") {
                match source.as_str() {
                    "DEPTH_ASYNC" => *source = "DEPTH_LINEAR".into(),
                    "DOF_BUFF_1" => *source = "DOF_BUFF_0".into(),
                    _ => {}
                }
            }
            taking = item.name != "EndTarget";
            passes.push(XMLNode::Element(item));
        }
    }
    if copied != targets.len() + 1 || taking {
        return Err(invalid("Unexpected desktop DoF passes"));
    }

    let mut commands = vec![
        command(
            "If",
            &[
                ("conditionType", "stage"),
                ("id", CLEAN),
                ("enabled", "true"),
            ],
        ),
        command(
            "If",
            &[
                ("conditionType", "variable"),
                ("id", DOF_VARIABLE),
                ("test", "greater"),
                ("value", "0"),
            ],
        ),
    ];
    for mode in Focus::MODES {
        for distance in 0..FOCUS_DISTANCES.len() {
            for width in 0..FOCUS_WIDTHS.len() {
                let focus = Focus {
                    mode,
                    distance,
                    width,
                };
                let [a, b, c, d] = focus.uniform().map(|value| value.to_string());
                commands.extend([
                    command(
                        "If",
                        &[
                            ("conditionType", "variable"),
                            ("id", DOF_VARIABLE),
                            ("test", "equal"),
                            ("value", &focus.selector().to_string()),
                        ],
                    ),
                    command(
                        "SetUniform",
                        &[
                            ("material", DOF_MATERIAL),
                            ("uniform", DOF_UNIFORM),
                            ("a", &a),
                            ("b", &b),
                            ("c", &c),
                            ("d", &d),
                        ],
                    ),
                    command("EndIf", &[]),
                ]);
            }
        }
    }
    commands.extend(passes);
    commands.push(command("EndIf", &[]));
    commands.push(command("EndIf", &[]));
    stage(root, "PostProcessResolve")?
        .children
        .splice(..0, commands);
    Ok(())
}

fn add_lens_flare(root: &mut Element, desktop: &mut Element) -> io::Result<()> {
    let targets = [
        "LENS_SUNBUF_A",
        "LENS_SUNBUF_B",
        "LENS_BLURBUF",
        "LENS_FLAREBUF",
        "LENS_ANASRCBUF",
        "LENS_ANARESBUF",
        "LENS_ANABUF_A",
        "LENS_ANABUF_B",
    ];
    add_optical_targets(root, desktop, FLARE_VARIABLE, &targets)?;

    let sun = stage(desktop, "LensSun")?;
    let first_sun_target = sun
        .children
        .iter()
        .position(|node| {
            node.as_element().is_some_and(|item| {
                item.name == "BeginTarget" && attr(item, "target") == Some("LENS_SUNBUF_A")
            })
        })
        .ok_or_else(|| invalid("Missing stock lens flare sunlight input"))?;
    let mut passes: Vec<_> = sun.children[first_sun_target..]
        .iter()
        .filter_map(XMLNode::as_element)
        .cloned()
        .collect();
    for name in ["LensFlare", "LensFlareAnamorphic"] {
        passes.extend(
            stage(desktop, name)?
                .children
                .iter()
                .filter_map(XMLNode::as_element)
                .cloned(),
        );
    }
    for pass in &mut passes {
        pass.attributes.shift_remove("compute");
        if let Some(source) = pass.attributes.get_mut("sourceRT") {
            match source.as_str() {
                "HDRBUF_0" => *source = "HDRBUF_1".into(),
                "LENS_BRIGHTBUF" => *source = "BLOOM_BLURBUF_8A".into(),
                "LENS_EFFECTS" => *source = "BLOOM_BLURBUF_4A".into(),
                _ => {}
            }
        }
    }
    let mut commands = vec![
        command(
            "If",
            &[
                ("conditionType", "stage"),
                ("id", CLEAN),
                ("enabled", "true"),
            ],
        ),
        command(
            "If",
            &[
                ("conditionType", "variable"),
                ("id", FLARE_VARIABLE),
                ("test", "equal"),
                ("value", "1"),
            ],
        ),
        // This additive pass needs a defined value in its private target.
        command("BeginTarget", &[("target", "LENS_ANASRCBUF")]),
        command("ClearTarget", &[("colBuf0", "true")]),
        command("EndTarget", &[("flushCB", "true"), ("flushDB", "false")]),
    ];
    commands.extend(passes.into_iter().map(XMLNode::Element));
    commands.extend([
        command("BeginTarget", &[("target", "HDRBUF_1")]),
        command("ColourMask", &[("channels", "RGB")]),
        command(
            "BindBuffer",
            &[
                ("sampler", "gBufferMap"),
                ("sourceRT", "LENS_FLAREBUF"),
                ("bufIndex", "0"),
            ],
        ),
        command(
            "SetContext",
            &[
                ("zwrite", "false"),
                ("colourWrite", "true"),
                ("cullMode", "none"),
                ("blendMode", "add"),
                ("depthTest", "always"),
            ],
        ),
        command(
            "DrawQuadMT",
            &[
                ("material", "materials/PostProcess.material.mbin"),
                ("context", "COPY_ADD"),
            ],
        ),
        command("UnbindBuffers", &[]),
        command("EndTarget", &[("flushCB", "true"), ("flushDB", "false")]),
        command("EndIf", &[]),
        command("EndIf", &[]),
    ]);
    stage(root, "PostProcessResolve")?
        .children
        .splice(..0, commands);
    Ok(())
}

fn resize(element: &mut Element, width: &str, height: &str, found_target: &mut bool) {
    if element.name == "RenderTarget" {
        *found_target = true;
        if !element.attributes.contains_key("width") && !element.attributes.contains_key("height") {
            for (key, value) in [
                ("width", width),
                ("height", height),
                ("resScaling", "false"),
                ("applyDrs", "false"),
            ] {
                element.attributes.insert(key.into(), value.into());
            }
            element.attributes.shift_remove("crossPipeShareId");
            if attr(element, "depthBufUsesBB") == Some("true") {
                element
                    .attributes
                    .insert("depthBufUsesBB".into(), "false".into());
            }
        }
    }
    if element.name == "Stage" {
        element
            .children
            .retain(|child| !tag(child, "UpdateFoveatedRendering"));
        for child in element
            .children
            .iter_mut()
            .filter_map(XMLNode::as_mut_element)
        {
            for (key, value) in [
                ("ShadingRate", "Image"),
                ("vrsImageAutoVR", "true"),
                ("fsrMode", "distort"),
            ] {
                if attr(child, key) == Some(value) {
                    child.attributes.shift_remove(key);
                }
            }
            for key in ["conditionType", "type"] {
                if attr(child, key) == Some("foveated") {
                    child.attributes.insert(key.into(), "stage".into());
                    child.attributes.insert("id".into(), FOVEATED_OFF.into());
                }
            }
        }
    }
    for child in element
        .children
        .iter_mut()
        .filter_map(XMLNode::as_mut_element)
    {
        resize(child, width, height, found_target);
    }
}

fn sky_inputs(root: &mut Element) -> io::Result<()> {
    let water_mask = stage(root, "MeshWaterMask")?;
    let neutral = water_mask
        .children
        .windows(4)
        .find(|block| {
            block
                .iter()
                .zip(["BeginTarget", "ColourMask", "ClearTarget", "EndTarget"])
                .all(|(node, name)| tag(node, name))
                && block[0].as_element().is_some_and(|node| {
                    node.attributes.len() == 1
                        && attr(node, "target") == Some("DEPTH_EXCLUSION_VOLUMES")
                })
                && block[2].as_element().is_some_and(|node| {
                    attr(node, "col_R") == Some("1.0") && attr(node, "colBuf0") == Some("true")
                })
        })
        .ok_or_else(|| invalid("Missing stock cloud exclusion initialization"))?
        .to_vec();
    let opaque = stage(root, "Attributes")?;
    if !opaque
        .children
        .last()
        .is_some_and(|node| tag(node, "EndTarget"))
    {
        return Err(invalid("Unexpected opaque target layout"));
    }
    opaque.children.extend(neutral);

    let depth = stage(root, "MeshWaterDepthCopyFrontForVolumetrics")?;
    let mut commands = std::mem::take(&mut depth.children);
    let targets: Vec<_> = commands
        .iter()
        .enumerate()
        .filter_map(|(index, node)| {
            let element = node.as_element()?;
            (element.name == "BeginTarget").then_some((index, attr(element, "target")))
        })
        .collect();
    let [
        (_, Some("DEPTH_WATER_LINEAR")),
        (ordinary, Some("DEPTH_WATER_LINEAR")),
        (down, Some("DEPTH_WATER_DOWN")),
    ] = targets.as_slice()
    else {
        return Err(invalid("Unexpected water depth targets"));
    };
    let (ordinary, down) = (*ordinary, *down);
    if !commands
        .first()
        .and_then(XMLNode::as_element)
        .is_some_and(|node| attr(node, "source") == Some("WaterRenderer_MeshedDeferred"))
        || !commands.last().is_some_and(|node| tag(node, "EndIf"))
        || !tag(&commands[ordinary - 1], "Else")
        || !tag(&commands[down - 1], "EndIf")
    {
        return Err(invalid("Missing dry depth fallback"));
    }
    let fallback = commands[ordinary..down - 1].to_vec();
    let close = commands.pop().unwrap();
    commands.splice(
        down..down,
        std::iter::once(command("Else", &[]))
            .chain(fallback)
            .chain(Some(close)),
    );
    for draw in commands.iter_mut().filter_map(XMLNode::as_mut_element) {
        if draw.name == "DrawQuadMT" {
            draw.attributes.shift_remove("compute");
        }
    }
    depth.children = commands;

    let clouds = stage(root, "CloudsForWorldsAsync")?;
    let find = |name: &str, key_value: Option<(&str, &str)>| -> io::Result<usize> {
        let mut positions = clouds
            .children
            .iter()
            .enumerate()
            .filter_map(|(index, node)| {
                let value = node.as_element()?;
                (value.name == name
                    && key_value.is_none_or(|(key, expected)| attr(value, key) == Some(expected)))
                .then_some(index)
            });
        let position = positions
            .next()
            .ok_or_else(|| invalid(format!("Missing cloud stage command {name}")))?;
        if positions.next().is_some() {
            return Err(invalid(format!("Ambiguous cloud command {name}")));
        }
        Ok(position)
    };
    let swap = find("SwapTargets", None)?;
    let history = find("BindBuffer", Some(("frameIdx", "prev")))?;
    let resolve = find("DrawQuad", Some(("context", "CLOUDS_TEMPORAL")))?;
    let swap_node = clouds.children[swap].as_element().unwrap();
    let history_node = clouds.children[history].as_element().unwrap();
    if attr(swap_node, "targetA") != Some("CLOUDS_FINAL")
        || attr(swap_node, "targetB") != Some("CLOUDS_HISTORY")
        || attr(history_node, "sampler") != Some("gBuffer2Map")
        || attr(history_node, "sourceRT") != Some("CLOUDS_HISTORY")
        || history >= resolve
    {
        return Err(invalid("Unexpected stock clouds history setup"));
    }
    let history_node = clouds.children[history].as_mut_element().unwrap();
    history_node
        .attributes
        .insert("sourceRT".into(), "CLOUDS_COLOUR".into());
    history_node.attributes.shift_remove("frameIdx");
    clouds.children.remove(swap);
    clouds
        .children
        .insert(1, command("SyncGraphicsToCompute", &[("compute", "async")]));
    clouds.children.insert(
        clouds.children.len() - 1,
        command("SyncComputeToGraphics", &[("compute", "async")]),
    );
    Ok(())
}

fn base_output(combine: &mut Element) -> io::Result<()> {
    let mut count = 0;
    let mut commands = Vec::new();
    for node in std::mem::take(&mut combine.children) {
        if let Some(discard) = node
            .as_element()
            .filter(|element| element.name == "DiscardTargetContents")
        {
            if discard.attributes.len() != 1 || attr(discard, "colBuf0") != Some("true") {
                return Err(invalid("Unexpected base thumbnail output branch"));
            }
            count += 1;
            commands.push(command(
                "ClearTarget",
                &[
                    ("depthBuf", "false"),
                    ("colBuf0", "true"),
                    ("col_R", "0.0"),
                    ("col_G", "0.0"),
                    ("col_B", "0.0"),
                    ("col_A", "1.0"),
                ],
            ));
            commands.push(command("ColourMask", &[("channels", "RGB")]));
        } else {
            commands.push(node);
        }
    }
    if count != 3 {
        return Err(invalid("Expected three base thumbnail output branches"));
    }
    commands.push(command("ColourMask", &[("channels", "RGBA")]));
    combine.children = commands;
    Ok(())
}

#[cfg(test)]
mod preview_tests {
    use super::*;

    #[test]
    fn preview_blur_scales_with_resolution_without_shifting_the_focus_plane() {
        let mut commands = Element::parse(
            br#"<Stage>
               <SetUniform material="materials/DepthOfField.material.mbin" uniform="gDoFParamsVec4"
                  a="0.45" b="9" c="7" d="2" />
               <SetUniform material="materials/DepthOfField.material.mbin" uniform="gDoFParamsVec4"
                  a="1" b="8.5" c="7.5" d="1" />
               <SetUniform material="materials/Other.material.mbin" uniform="gOtherVec4" a="1" />
             </Stage>"#
                .as_slice(),
        )
        .unwrap();
        assert_eq!(scale_focus(&mut commands, 1.0 / 3.0).unwrap(), 2);
        let rows: Vec<_> = commands
            .children
            .iter()
            .filter_map(XMLNode::as_element)
            .collect();
        assert!((attr(rows[0], "a").unwrap().parse::<f32>().unwrap() - 0.15).abs() < 1e-6);
        assert!((attr(rows[1], "a").unwrap().parse::<f32>().unwrap() - 1.0 / 3.0).abs() < 1e-6);
        assert_eq!(attr(rows[1], "b"), Some("8.5"));
        assert_eq!(attr(rows[1], "c"), Some("7.5"));
        assert_eq!(attr(rows[1], "d"), Some("1"));
        assert_eq!(attr(rows[2], "a"), Some("1"));
    }
}
