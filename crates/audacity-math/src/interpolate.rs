//! Least-Squares AutoRegression (LSAR) audio repair interpolation with linear fallback.
//!
//! Ported from `libraries/lib-math/InterpolateAudio.cpp`.

use crate::matrix::{Matrix, Vector};

fn linear_interpolate_audio(buffer: &mut [f32], first_bad: usize, num_bad: usize) {
    let len = buffer.len();
    let decay = 0.9_f32;

    if first_bad == 0 {
        let mut delta = buffer[num_bad] - buffer[num_bad + 1];
        let mut value = buffer[num_bad];
        for i in (0..num_bad).rev() {
            value += delta;
            buffer[i] = value;
            value *= decay;
            delta *= decay;
        }
    } else if first_bad + num_bad == len {
        let mut delta = buffer[first_bad - 1] - buffer[first_bad - 2];
        let mut value = buffer[first_bad - 1];
        for sample in &mut buffer[first_bad..first_bad + num_bad] {
            value += delta;
            *sample = value;
            value *= decay;
            delta *= decay;
        }
    } else {
        let v1 = buffer[first_bad - 1];
        let v2 = buffer[first_bad + num_bad];
        let mut value = v1;
        let delta = (v2 - v1) / ((num_bad + 1) as f32);
        for sample in &mut buffer[first_bad..first_bad + num_bad] {
            value += delta;
            *sample = value;
        }
    }
}

/// Repairs a contiguous range `buffer[first_bad..first_bad + num_bad]` using LSAR
/// (falling back to linear interpolation when insufficient context exists or a matrix is singular).
pub fn interpolate_audio(buffer: &mut [f32], first_bad: usize, num_bad: usize) {
    let len = buffer.len();
    assert!(len > 0 && num_bad < len && first_bad + num_bad <= len);

    if num_bad == 0 || num_bad >= len {
        return;
    }

    if first_bad == 0 {
        buffer.reverse();
        interpolate_audio(buffer, len - num_bad, num_bad);
        buffer.reverse();
        return;
    }

    let mut s = Vector::from_f32_slice(buffer);

    let left_ctx = first_bad.saturating_sub(1);
    let right_ctx = len.saturating_sub(first_bad + num_bad).saturating_sub(1);
    let p = (num_bad * 3).min(50).min(left_ctx.max(right_ctx));

    if p < 3 || p >= len {
        linear_interpolate_audio(buffer, first_bad, num_bad);
        return;
    }

    // Tiny deterministic noise (~1 bit in 16-bit audio) to avoid nearly-singular matrices.
    // Uses Park-Miller LCG matching BSD/macOS `(rand() - (RAND_MAX / 2)) / (RAND_MAX * 10000.0)`.
    const RAND_MAX: u64 = 2_147_483_647;
    let mut rng: u64 = 42;
    for i in 0..len {
        rng = (rng * 16_807) % RAND_MAX;
        let r = rng as i64;
        let half = (RAND_MAX / 2) as i64;
        s[i] += ((r - half) as f64) / ((RAND_MAX as f64) * 10_000.0);
    }

    let mut x = Matrix::zeros(p, p);
    let mut b = Vector::zeros(p);

    for i in 0..(len - p) {
        if i + p < first_bad || i >= first_bad + num_bad {
            for row in 0..p {
                for col in 0..p {
                    x[row][col] += s[i + row] * s[i + col];
                }
                b[row] += s[i + p] * s[i + row];
            }
        }
    }

    let Some(x_inv) = x.invert() else {
        linear_interpolate_audio(buffer, first_bad, num_bad);
        return;
    };

    let a = x_inv.mul_vec(&b);

    let mut mat_a = Matrix::zeros(len - p, len);
    for row in 0..(len - p) {
        for col in 0..p {
            mat_a[row][row + col] = -a[col];
        }
        mat_a[row][row + p] = 1.0;
    }

    let a_u = mat_a.subset(0, len - p, first_bad, num_bad);
    let a_left = mat_a.subset(0, len - p, 0, first_bad);
    let a_right = mat_a.subset(0, len - p, first_bad + num_bad, len - (first_bad + num_bad));
    let a_k = a_left.concatenate_cols(&a_right);

    let s_left = s.subset(0, first_bad);
    let s_right = s.subset(first_bad + num_bad, len - (first_bad + num_bad));
    let s_k = s_left.concatenate(&s_right);

    let a_u_t = a_u.transpose();
    let x1 = a_u_t.mul_mat(&a_u);
    let Some(x2) = x1.invert() else {
        linear_interpolate_audio(buffer, first_bad, num_bad);
        return;
    };

    let x2b = x2.scale(-1.0);
    let x3 = x2b.mul_mat(&a_u_t);
    let x4 = x3.mul_mat(&a_k);
    let s_u = x4.mul_vec(&s_k);

    for i in 0..num_bad {
        buffer[first_bad + i] = s_u[i] as f32;
    }
}
