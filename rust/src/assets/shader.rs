use regex::bytes::Regex;
use std::io;

use super::{invalid, replace_once};

pub fn alternate_context(data: &[u8]) -> io::Result<Vec<u8>> {
    let rule = Regex::new(r"context \[ [^\r\n]+ \] SCREENEFFECT_VR\s*\{[^}]+\}").unwrap();
    let mut matches = rule.find_iter(data);
    let block = matches
        .next()
        .ok_or_else(|| invalid("Missing SCREENEFFECT_VR shader context"))?
        .as_bytes();
    if matches.next().is_some() {
        return Err(invalid("Ambiguous SCREENEFFECT_VR shader context"));
    }
    let alternate = replace_once(block, b"] SCREENEFFECT_VR", b"] NMSPHOTO_VR")?;
    replace_once(data, block, &[block, b"\n\n", &alternate].concat())
}

fn instruction(opcode: u32, operands: &[u32]) -> Vec<u8> {
    let first = (((operands.len() + 1) as u32) << 16) | opcode;
    std::iter::once(first)
        .chain(operands.iter().copied())
        .flat_map(u32::to_le_bytes)
        .collect()
}

fn output_ids(fragment: bool) -> [u32; 4] {
    if fragment {
        [1202, 2190, 2219, 2248]
    } else {
        [1212, 2230, 2259, 2288]
    }
}

fn output(fragment: bool, alpha: u32) -> Vec<u8> {
    let [result, red, green, blue] = output_ids(fragment);
    instruction(80, &[440, result, red, green, blue, alpha])
}

pub fn photo_combine(data: &[u8], fragment: bool) -> io::Result<Vec<u8>> {
    let (result, colour, factor, alpha, bits) = if fragment {
        (1186, 1159, 1183, 823, 0x3e800000)
    } else {
        (1196, 1169, 1193, 230, 0x3f000000)
    };
    let one = instruction(43, &[35, 144, 0x3f800000]);
    let marker = instruction(43, &[35, alpha, bits]);
    for constant in [&one, &marker] {
        if data
            .windows(constant.len())
            .filter(|part| part == &constant.as_slice())
            .count()
            != 1
        {
            return Err(invalid("Unexpected photo shader constants"));
        }
    }
    let without_vignette = replace_once(
        data,
        &instruction(142, &[47, result, colour, factor]),
        &instruction(142, &[47, result, colour, 144]),
    )?;
    replace_once(
        &without_vignette,
        &output(fragment, 144),
        &output(fragment, alpha),
    )
}

pub fn reference_combine(data: &[u8], fragment: bool) -> io::Result<Vec<u8>> {
    let (pointer, uniforms, zero, marker) = if fragment {
        (572, 570, 542, 0x3f400000)
    } else {
        (583, 580, 581, 0x3f600000)
    };
    let first = instruction(54, &[31, 33, 0, 32]);
    let constants = [
        instruction(43, &[53, 37, 32]),
        instruction(43, &[35, 38, 0x44f00000]),
        instruction(43, &[35, 39, 0x44870000]),
        instruction(43, &[35, 40, marker]),
        first.clone(),
    ]
    .concat();
    let alpha = [
        instruction(65, &[pointer, 41, uniforms, zero, zero, 37, 141]),
        instruction(65, &[pointer, 42, uniforms, zero, zero, 37, 145]),
        instruction(61, &[35, 43, 41]),
        instruction(61, &[35, 44, 42]),
        instruction(180, &[155, 45, 43, 38]),
        instruction(180, &[155, 46, 44, 39]),
        instruction(167, &[155, 48, 45, 46]),
        instruction(169, &[35, 49, 48, 40, 144]),
        output(fragment, 49),
    ]
    .concat();
    let data = replace_once(data, &first, &constants)?;
    let mut data = replace_once(&data, &output(fragment, 144), &alpha)?;
    data[8..12].copy_from_slice(&0x00070000u32.to_le_bytes());
    Ok(data)
}
