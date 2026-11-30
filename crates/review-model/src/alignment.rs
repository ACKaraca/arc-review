//! Point-pair alignment (RV-FED-022): the rigid transform that best fits one to three pairs
//! of corresponding points, solved as the least-squares rotation of Horn's unit-quaternion
//! method and the translation between the centroids.
//!
//! The pairs name points in project coordinates: where a point of the moving source now lies
//! and where it should lie. One pair places by translation alone; with two or three pairs the
//! rotation comes from the eigenvector of the largest eigenvalue of Horn's symmetric 4×4
//! matrix, found with a bounded number of Jacobi sweeps. The solver is deterministic, uses
//! plain `f64` arithmetic and never panics.

/// Why the fit of a point-pair set failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignError {
    /// A pair holds a non-finite coordinate.
    NonFinite,
    /// The pairs do not name a rotation: no pair, more than three, or a pair set whose source
    /// or target points coincide so that no direction is given.
    Degenerate,
}

/// One pair of corresponding points in project coordinates: `source` is where a point of the
/// moving source now lies, `target` where it should lie after the alignment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointPair {
    /// The current position of the point.
    pub source: [f64; 3],
    /// The position the point should reach.
    pub target: [f64; 3],
}

/// The solved rigid transform: a unit quaternion in x, y, z, w order and a translation in
/// project coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigidTransform {
    /// The rotation as a unit quaternion.
    pub rotation: [f64; 4],
    /// The translation in project coordinates.
    pub translation: [f64; 3],
}

/// The most pairs one alignment fits.
pub const MAX_PAIRS: usize = 3;
/// The Jacobi sweeps the eigensolver runs at most; each visits every off-diagonal element
/// once. The matrix is 4×4, so this bounds the work the solver does on hostile inputs.
const MAX_SWEEPS: usize = 32;
/// The off-diagonal size under which the eigensolver has converged: the 4×4 matrix is built
/// from point coordinates in metres, so this is far below any survey tolerance.
const OFF_EPSILON: f64 = 1e-15;

/// The rigid transform that best fits `pairs`, and the residual of each pair: how far its
/// target point stays from the transformed source point.
///
/// # Errors
///
/// [`AlignError::NonFinite`] for a non-finite coordinate and [`AlignError::Degenerate`] for an
/// empty set, more than [`MAX_PAIRS`] pairs, or a set of two or more pairs whose source or
/// target points all coincide, so that no rotation is determined.
pub fn fit_rigid_transform(pairs: &[PointPair]) -> Result<(RigidTransform, Vec<f64>), AlignError> {
    if pairs.is_empty() || pairs.len() > MAX_PAIRS || !pairs.iter().all(finite_pair) {
        return Err(AlignError::Degenerate);
    }
    if pairs.len() == 1 {
        // A single pair places by translation alone.
        let pair = pairs[0];
        let translation = [
            pair.target[0] - pair.source[0],
            pair.target[1] - pair.source[1],
            pair.target[2] - pair.source[2],
        ];
        let transform = RigidTransform {
            rotation: [0.0, 0.0, 0.0, 1.0],
            translation,
        };
        return Ok((transform, residuals(pairs, &transform)));
    }
    let (rotation, translation) = fit_rotation_and_translation(pairs)?;
    let transform = RigidTransform {
        rotation,
        translation,
    };
    Ok((transform, residuals(pairs, &transform)))
}

/// The residual of every pair under `transform`: the distance between the transformed source
/// point and the target point.
#[must_use]
pub fn residuals(pairs: &[PointPair], transform: &RigidTransform) -> Vec<f64> {
    pairs
        .iter()
        .map(|pair| {
            let rotated = crate::federation::rotate_by(transform.rotation, pair.source);
            let delta = [
                rotated[0] + transform.translation[0] - pair.target[0],
                rotated[1] + transform.translation[1] - pair.target[1],
                rotated[2] + transform.translation[2] - pair.target[2],
            ];
            delta[0].hypot(delta[1]).hypot(delta[2])
        })
        .collect()
}

/// True when both points of the pair are finite.
fn finite_pair(pair: &PointPair) -> bool {
    pair.source.into_iter().all(f64::is_finite) && pair.target.into_iter().all(f64::is_finite)
}

/// Horn's unit-quaternion fit of two or more pairs: the cross-covariance of the centered
/// points, its symmetric 4×4 matrix, and the unit eigenvector of the matrix's largest
/// eigenvalue, found by cyclic Jacobi sweeps.
fn fit_rotation_and_translation(pairs: &[PointPair]) -> Result<([f64; 4], [f64; 3]), AlignError> {
    let count = f64::from(u32::try_from(pairs.len()).unwrap_or(u32::MAX));
    let mut source_mean = [0.0; 3];
    let mut target_mean = [0.0; 3];
    for pair in pairs {
        for axis in 0..3 {
            source_mean[axis] += pair.source[axis] / count;
            target_mean[axis] += pair.target[axis] / count;
        }
    }
    // The cross-covariance s[a][b] of the source-centered coordinates against the
    // target-centered ones, and the squared spreads of both point sets.
    let mut covariance = [[0.0; 3]; 3];
    let mut source_spread = [0.0; 3];
    let mut target_spread = [0.0; 3];
    for pair in pairs {
        for a in 0..3 {
            for b in 0..3 {
                covariance[a][b] +=
                    (pair.source[a] - source_mean[a]) * (pair.target[b] - target_mean[b]);
            }
            let source_delta = pair.source[a] - source_mean[a];
            source_spread[a] += source_delta * source_delta;
            let target_delta = pair.target[a] - target_mean[a];
            target_spread[a] += target_delta * target_delta;
        }
    }
    if !source_spread.iter().any(|&value| value > 0.0)
        || !target_spread.iter().any(|&value| value > 0.0)
    {
        // The points of one side all coincide: no direction is given on either side.
        return Err(AlignError::Degenerate);
    }
    let matrix = horn_matrix(covariance);
    let (rotation, _) = largest_eigenvector(matrix)?;
    // The translation places the rotated source centroid on the target centroid.
    let rotated = crate::federation::rotate_by(rotation, source_mean);
    let translation = [
        target_mean[0] - rotated[0],
        target_mean[1] - rotated[1],
        target_mean[2] - rotated[2],
    ];
    Ok((rotation, translation))
}

/// The symmetric 4×4 matrix of the cross-covariance `s`, in x, y, z, w quaternion order: the
/// unit eigenvector of its largest eigenvalue is the rotation that carries the source points
/// onto the targets. Derived by expanding the fit objective
/// Σ t̂·R(q)ŝ for the unit quaternion q.
fn horn_matrix(s: [[f64; 3]; 3]) -> [[f64; 4]; 4] {
    let [sxx, sxy, sxz] = [s[0][0], s[0][1], s[0][2]];
    let [syx, syy, syz] = [s[1][0], s[1][1], s[1][2]];
    let [szx, szy, szz] = [s[2][0], s[2][1], s[2][2]];
    [
        [sxx - syy - szz, sxy + syx, sxz + szx, syz - szy],
        [sxy + syx, -sxx + syy - szz, syz + szy, szx - sxz],
        [sxz + szx, syz + szy, -sxx - syy + szz, sxy - syx],
        [syz - szy, szx - sxz, sxy - syx, sxx + syy + szz],
    ]
}

/// The unit eigenvector of the largest eigenvalue of the symmetric 4×4 `matrix` and that
/// eigenvalue, by cyclic Jacobi sweeps over the off-diagonal elements. At most [`MAX_SWEEPS`]
/// sweeps run; a sweep that cannot reduce the off-diagonal norm ends the iteration early.
fn largest_eigenvector(matrix: [[f64; 4]; 4]) -> Result<([f64; 4], f64), AlignError> {
    let mut a = matrix;
    // The accumulated rotations, applied to the eigenvector basis; column `j` holds the
    // eigenvector of `a[j][j]` as the sweeps converge.
    let mut vectors = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    for _ in 0..MAX_SWEEPS {
        let off: f64 = a
            .iter()
            .enumerate()
            .map(|(row, line)| {
                line.iter()
                    .enumerate()
                    .filter(|(column, _)| column != &row)
                    .map(|(_, value)| value.abs())
                    .sum::<f64>()
            })
            .sum();
        if !off.is_finite() {
            return Err(AlignError::NonFinite);
        }
        if off <= OFF_EPSILON {
            break;
        }
        let mut rotated = false;
        for p in 0..4 {
            for q in (p + 1)..4 {
                if a[p][q].abs() <= f64::EPSILON {
                    continue;
                }
                // The Jacobi rotation angle that zeroes a[p][q]: the tangent is the stable
                // root of t² + 2τt − 1 = 0 for τ = (a[q][q] − a[p][p]) / (2·a[p][q]); equal
                // diagonals give τ = 0 and the tangent 1, a 45-degree half rotation.
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let sign = if theta < 0.0 { -1.0 } else { 1.0 };
                let tangent = sign / (theta.abs() + (1.0 + theta * theta).sqrt());
                let cosine = (1.0 + tangent * tangent).recip().sqrt();
                let sine = tangent * cosine;
                if !cosine.is_finite() || !sine.is_finite() {
                    return Err(AlignError::NonFinite);
                }
                jacobi_rotate(&mut a, &mut vectors, p, q, cosine, sine, tangent);
                rotated = true;
            }
        }
        if !rotated {
            break;
        }
    }
    // The largest diagonal entry after convergence names the eigenvector column.
    let mut best = 0;
    for column in 1..4 {
        if a[column][column] > a[best][best] {
            best = column;
        }
    }
    let mut vector = [
        vectors[0][best],
        vectors[1][best],
        vectors[2][best],
        vectors[3][best],
    ];
    let length = vector.iter().fold(0.0_f64, |acc, value| acc.hypot(*value));
    if !length.is_finite() || length == 0.0 {
        return Err(AlignError::Degenerate);
    }
    vector = vector.map(|value| value / length);
    // The quaternion's scalar part is never negative: a transform and its negated quaternion
    // rotate the same, and this keeps the result deterministic.
    if vector[3] < 0.0 {
        vector = vector.map(|value| -value);
    }
    Ok((vector, a[best][best]))
}

/// One Jacobi rotation: zeroes `a[p][q]` and rotates the off-diagonal elements and the
/// eigenvector columns. With the rotation angle's `tangent`, the diagonal entries move by
/// `tangent` times the zeroed element.
fn jacobi_rotate(
    a: &mut [[f64; 4]; 4],
    vectors: &mut [[f64; 4]; 4],
    p: usize,
    q: usize,
    cosine: f64,
    sine: f64,
    tangent: f64,
) {
    let (app, apq) = (a[p][p], a[p][q]);
    for row in 0..4 {
        if row != p && row != q {
            let (arp, arq) = (a[row][p], a[row][q]);
            a[row][p] = cosine * arp - sine * arq;
            a[row][q] = sine * arp + cosine * arq;
            a[p][row] = a[row][p];
            a[q][row] = a[row][q];
        }
        let (vrp, vrq) = (vectors[row][p], vectors[row][q]);
        vectors[row][p] = cosine * vrp - sine * vrq;
        vectors[row][q] = sine * vrp + cosine * vrq;
    }
    a[p][p] = app - tangent * apq;
    a[q][q] += tangent * apq;
    a[p][q] = 0.0;
    a[q][p] = 0.0;
}

#[cfg(test)]
mod tests {
    #![allow(clippy::panic, reason = "test code asserts on checked fits")]

    use super::*;

    /// True when every value of `left` is within `epsilon` of `right`.
    fn close(left: &[f64], right: &[f64], epsilon: f64) -> bool {
        left.iter()
            .zip(right)
            .all(|(a, b)| (a - b).abs() <= epsilon)
    }

    fn pair(source: [f64; 3], target: [f64; 3]) -> PointPair {
        PointPair { source, target }
    }

    #[test]
    fn one_pair_places_by_translation_alone() {
        let fit = fit_rigid_transform(&[pair([1.0, 2.0, 3.0], [11.0, -2.0, 5.0])]);
        assert_eq!(
            fit,
            Ok((
                RigidTransform {
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    translation: [10.0, -4.0, 2.0],
                },
                vec![0.0],
            ))
        );
    }

    #[test]
    fn two_pairs_with_matching_distances_fit_without_residual() {
        // A quarter turn about z: the direction from the first to the second source point is
        // carried onto the direction between the targets, with the same length.
        let pairs = [
            pair([0.0, 0.0, 0.0], [5.0, 5.0, 0.0]),
            pair([1.0, 0.0, 0.0], [5.0, 6.0, 0.0]),
        ];
        match fit_rigid_transform(&pairs) {
            Ok((transform, residuals)) => {
                assert!(
                    residuals.iter().all(|residual| *residual <= 1e-9),
                    "{transform:?}"
                );
            }
            Err(_) => panic!("the two pairs fit a rigid transform"),
        }
    }

    #[test]
    fn three_pairs_recover_a_known_rigid_transform() {
        // A quarter turn about z and a translation, applied to three points that span all
        // three axes; an unpaired known point must reach its image within tolerance.
        let quarter = [
            0.0,
            0.0,
            std::f64::consts::FRAC_1_SQRT_2,
            std::f64::consts::FRAC_1_SQRT_2,
        ];
        let image = |point: [f64; 3]| -> [f64; 3] {
            let rotated = crate::federation::rotate_by(quarter, point);
            [rotated[0] + 10.0, rotated[1] + 20.0, rotated[2] + 30.0]
        };
        let sources = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let pairs: Vec<PointPair> = sources
            .iter()
            .map(|point| pair(*point, image(*point)))
            .collect();
        let (transform, residuals) = match fit_rigid_transform(&pairs) {
            Ok(fit) => fit,
            Err(error) => {
                panic!("three spanning pairs fit: {error:?}");
            }
        };
        assert!(
            residuals.iter().all(|residual| *residual <= 1e-9),
            "{transform:?} {residuals:?}"
        );
        assert!(close(&transform.translation, &[10.0, 20.0, 30.0], 1e-9));
        assert!(close(&transform.rotation, &quarter, 1e-9));
        let placed = crate::federation::rotate_by(transform.rotation, [1.0, 2.0, 3.0]);
        let placed = [
            placed[0] + transform.translation[0],
            placed[1] + transform.translation[1],
            placed[2] + transform.translation[2],
        ];
        let expected = image([1.0, 2.0, 3.0]);
        assert!(close(&placed, &expected, 1e-9), "{placed:?} {expected:?}");
    }

    #[test]
    fn inconsistent_pairs_report_their_least_squares_residual() {
        // Two pairs whose distances differ by two metres: the best rigid fit leaves one metre
        // of residual on each pair.
        let pairs = [
            pair([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
            pair([1.0, 0.0, 0.0], [3.0, 0.0, 0.0]),
        ];
        let (transform, residuals) = match fit_rigid_transform(&pairs) {
            Ok(fit) => fit,
            Err(error) => {
                panic!("two collinear pairs still fit: {error:?}");
            }
        };
        assert!(
            residuals
                .iter()
                .all(|residual| (*residual - 1.0).abs() <= 1e-9),
            "{transform:?}"
        );
    }

    #[test]
    fn degenerate_pair_sets_are_refused() {
        assert_eq!(fit_rigid_transform(&[]), Err(AlignError::Degenerate));
        assert_eq!(
            fit_rigid_transform(&[
                pair([0.0; 3], [0.0; 3]),
                pair([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
                pair([2.0, 0.0, 0.0], [2.0, 0.0, 0.0]),
                pair([3.0, 0.0, 0.0], [3.0, 0.0, 0.0]),
            ]),
            Err(AlignError::Degenerate)
        );
        // The source points coincide: no direction.
        assert_eq!(
            fit_rigid_transform(&[pair([0.0; 3], [0.0; 3]), pair([0.0; 3], [5.0, 0.0, 0.0])]),
            Err(AlignError::Degenerate)
        );
        // The target points coincide: no direction either.
        assert_eq!(
            fit_rigid_transform(&[pair([0.0; 3], [4.0; 3]), pair([1.0, 0.0, 0.0], [4.0; 3])]),
            Err(AlignError::Degenerate)
        );
    }

    #[test]
    fn non_finite_pairs_are_refused() {
        assert_eq!(
            fit_rigid_transform(&[pair([f64::NAN, 0.0, 0.0], [0.0; 3])]),
            Err(AlignError::Degenerate)
        );
        assert_eq!(
            fit_rigid_transform(&[
                pair([0.0; 3], [0.0; 3]),
                pair([1.0, 0.0, f64::INFINITY], [1.0, 0.0, 0.0])
            ]),
            Err(AlignError::Degenerate)
        );
    }
}
