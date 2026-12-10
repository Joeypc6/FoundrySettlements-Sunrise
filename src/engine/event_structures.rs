use mod_api::*;
use std::ops::ControlFlow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacementError {
    Template(StructureTemplateError),
    Unsafe,
}

fn identifier(id: &str) -> bool {
    let Some((namespace, path)) = id.split_once(':') else {
        return false;
    };
    !namespace.is_empty()
        && !path.is_empty()
        && namespace
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_.-".contains(&b))
        && path
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_./-".contains(&b))
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Call only for trusted server-loaded event data, outside the global state lock.
pub fn run_function(host: &mut dyn ServerHost, id: &str) -> bool {
    identifier(id) && host.commands().run_command(&format!("function {id}"))
}

fn safe_volume(
    at: [i32; 3],
    size: [i32; 3],
    center: [i32; 3],
    radius: i32,
    protected: &[([i32; 3], [i32; 3])],
    mut safe: impl FnMut([i32; 3]) -> bool,
) -> bool {
    if radius < 0 || size.iter().any(|&n| n <= 0) {
        return false;
    }
    let Some(max_x) = at[0].checked_add(size[0] - 1) else {
        return false;
    };
    let Some(max_y) = at[1].checked_add(size[1] - 1) else {
        return false;
    };
    let Some(max_z) = at[2].checked_add(size[2] - 1) else {
        return false;
    };
    if size
        .into_iter()
        .try_fold(1_i64, |n, v| n.checked_mul(i64::from(v)))
        .is_none_or(|n| n > 1_000_000)
    {
        return false;
    }
    let max = [max_x, max_y, max_z];
    if [0, 2].into_iter().any(|i| {
        (i64::from(at[i]) - i64::from(center[i])).abs() > i64::from(radius)
            || (i64::from(max[i]) - i64::from(center[i])).abs() > i64::from(radius)
    }) {
        return false;
    }
    if protected
        .iter()
        .any(|(lo, hi)| (0..3).any(|i| lo[i] > hi[i]))
    {
        return false;
    }
    if protected
        .iter()
        .any(|(lo, hi)| (0..3).all(|i| at[i] <= hi[i] && max[i] >= lo[i]))
    {
        return false;
    }
    for x in at[0]..=max_x {
        for y in at[1]..=max_y {
            for z in at[2]..=max_z {
                if !safe([x, y, z]) {
                    return false;
                }
            }
        }
    }
    true
}

/// `protected` must include every player and colony building in this level; only an entirely empty volume is placed.
pub fn place_template(
    host: &mut dyn ServerHost,
    level: LevelRef,
    id: &str,
    at: [i32; 3],
    center: [i32; 3],
    radius: i32,
    protected: &[([i32; 3], [i32; 3])],
) -> Result<(), PlacementError> {
    let size = level
        .visit_structure_template(
            host,
            id,
            at,
            StructureRotation::None,
            StructureMirror::None,
            &mut |_| ControlFlow::Continue(()),
        )
        .map_err(PlacementError::Template)?;
    let Some(border) = level.world_border(&*host) else {
        return Err(PlacementError::Unsafe);
    };
    if !safe_volume(at, size, center, radius, protected, |p| {
        f64::from(p[0]) >= border[0]
            && f64::from(p[2]) >= border[1]
            && f64::from(p[0]) + 1.0 <= border[2]
            && f64::from(p[2]) + 1.0 <= border[3]
            && level.in_world_bounds(&*host, p) == Some(true)
            && level.is_loaded(&*host, p)
            && level
                .block_state(&*host, p)
                .is_some_and(|state| host.block_states().is_air(state) == Some(true))
    }) {
        return Err(PlacementError::Unsafe);
    }
    level
        .place_template(
            host,
            &StructureTemplateSource::id(id),
            at,
            at,
            StructureRotation::None,
            StructureMirror::None,
        )
        .map_err(PlacementError::Template)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn function_id_is_exactly_one_namespaced_identifier() {
        for id in ["a:b", "example:sub/path-1"] {
            assert!(identifier(id));
        }
        for id in [
            "a",
            ":b",
            "a:",
            "a:b c",
            "a:b\nkill",
            "#a:b",
            "a:b[foo]",
            "a:../x",
            "a:b//c",
            "A:b",
        ] {
            assert!(!identifier(id), "{id}");
        }
    }

    #[test]
    fn volume_requires_every_cell_and_avoids_protected_bounds() {
        let at = [10, 64, 10];
        assert!(safe_volume(at, [2, 2, 2], at, 8, &[], |_| true));
        assert!(!safe_volume(at, [2, 2, 2], at, 8, &[], |p| p != [11, 65, 11]));
        assert!(!safe_volume(
            at,
            [2, 2, 2],
            at,
            8,
            &[([11, 64, 11], [12, 70, 12])],
            |_| true
        ));
        assert!(!safe_volume(at, [2, 2, 2], at, 0, &[], |_| true));
        assert!(!safe_volume(
            [i32::MAX, 0, 0],
            [2, 1, 1],
            at,
            8,
            &[],
            |_| true
        ));
    }
}
