//! Dense `Vector` and `Matrix` linear algebra primitives, including Gauss-Jordan inversion.
//!
//! Ported from `libraries/lib-math/Matrix.cpp`. Used by `interpolate_audio`.

use std::ops::{Add, Index, IndexMut, Mul, Sub};

/// Double-precision mathematical vector.
#[derive(Debug, Clone, PartialEq)]
pub struct Vector {
    data: Vec<f64>,
}

impl Vector {
    pub fn zeros(len: usize) -> Self {
        Self {
            data: vec![0.0; len],
        }
    }

    pub fn from_f64_slice(slice: &[f64]) -> Self {
        Self {
            data: slice.to_vec(),
        }
    }

    pub fn from_f32_slice(slice: &[f32]) -> Self {
        Self {
            data: slice.iter().map(|&x| f64::from(x)).collect(),
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.data.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn sum(&self) -> f64 {
        self.data.iter().sum()
    }

    pub fn as_slice(&self) -> &[f64] {
        &self.data
    }

    pub fn subset(&self, start: usize, len: usize) -> Self {
        Self {
            data: self.data[start..start + len].to_vec(),
        }
    }

    pub fn concatenate(&self, other: &Self) -> Self {
        let mut data = Vec::with_capacity(self.len() + other.len());
        data.extend_from_slice(&self.data);
        data.extend_from_slice(&other.data);
        Self { data }
    }
}

impl Index<usize> for Vector {
    type Output = f64;
    #[inline]
    fn index(&self, idx: usize) -> &Self::Output {
        &self.data[idx]
    }
}

impl IndexMut<usize> for Vector {
    #[inline]
    fn index_mut(&mut self, idx: usize) -> &mut Self::Output {
        &mut self.data[idx]
    }
}

impl Add<&Vector> for &Vector {
    type Output = Vector;
    fn add(self, rhs: &Vector) -> Vector {
        assert_eq!(self.len(), rhs.len());
        Vector {
            data: self
                .data
                .iter()
                .zip(rhs.data.iter())
                .map(|(a, b)| a + b)
                .collect(),
        }
    }
}

impl Sub<&Vector> for &Vector {
    type Output = Vector;
    fn sub(self, rhs: &Vector) -> Vector {
        assert_eq!(self.len(), rhs.len());
        Vector {
            data: self
                .data
                .iter()
                .zip(rhs.data.iter())
                .map(|(a, b)| a - b)
                .collect(),
        }
    }
}

impl Mul<f64> for &Vector {
    type Output = Vector;
    fn mul(self, rhs: f64) -> Vector {
        Vector {
            data: self.data.iter().map(|&x| x * rhs).collect(),
        }
    }
}

/// Row-major dense matrix of `f64` values.
#[derive(Debug, Clone, PartialEq)]
pub struct Matrix {
    rows: usize,
    cols: usize,
    data: Vec<Vector>,
}

impl Matrix {
    pub fn zeros(rows: usize, cols: usize) -> Self {
        Self {
            rows,
            cols,
            data: (0..rows).map(|_| Vector::zeros(cols)).collect(),
        }
    }

    pub fn from_rows(rows: Vec<Vec<f64>>) -> Self {
        let r = rows.len();
        let c = rows.first().map_or(0, Vec::len);
        let data = rows
            .into_iter()
            .map(|row| {
                assert_eq!(row.len(), c);
                Vector { data: row }
            })
            .collect();
        Self {
            rows: r,
            cols: c,
            data,
        }
    }

    pub fn identity(n: usize) -> Self {
        let mut m = Self::zeros(n, n);
        for i in 0..n {
            m[i][i] = 1.0;
        }
        m
    }

    #[inline]
    pub fn rows(&self) -> usize {
        self.rows
    }

    #[inline]
    pub fn cols(&self) -> usize {
        self.cols
    }

    #[inline]
    pub fn swap_rows(&mut self, i: usize, j: usize) {
        self.data.swap(i, j);
    }

    pub fn to_flat_vec(&self) -> Vec<f64> {
        let mut out = Vec::with_capacity(self.rows * self.cols);
        for row in &self.data {
            out.extend_from_slice(row.as_slice());
        }
        out
    }

    pub fn scale(&self, factor: f64) -> Self {
        let mut m = Self::zeros(self.rows, self.cols);
        for i in 0..self.rows {
            for j in 0..self.cols {
                m[i][j] = self[i][j] * factor;
            }
        }
        m
    }

    pub fn transpose(&self) -> Self {
        let mut m = Self::zeros(self.cols, self.rows);
        for i in 0..self.rows {
            for j in 0..self.cols {
                m[j][i] = self[i][j];
            }
        }
        m
    }

    pub fn subset(
        &self,
        start_row: usize,
        num_rows: usize,
        start_col: usize,
        num_cols: usize,
    ) -> Self {
        let mut m = Self::zeros(num_rows, num_cols);
        for i in 0..num_rows {
            for j in 0..num_cols {
                m[i][j] = self[start_row + i][start_col + j];
            }
        }
        m
    }

    pub fn concatenate_cols(&self, right: &Self) -> Self {
        assert_eq!(self.rows, right.rows);
        let mut m = Self::zeros(self.rows, self.cols + right.cols);
        for i in 0..self.rows {
            for j in 0..self.cols {
                m[i][j] = self[i][j];
            }
            for j in 0..right.cols {
                m[i][j + self.cols] = right[i][j];
            }
        }
        m
    }

    pub fn mul_vec(&self, rhs: &Vector) -> Vector {
        assert_eq!(self.cols, rhs.len());
        let mut v = Vector::zeros(self.rows);
        for i in 0..self.rows {
            let mut acc = 0.0;
            for j in 0..self.cols {
                acc += self[i][j] * rhs[j];
            }
            v[i] = acc;
        }
        v
    }

    pub fn mul_mat(&self, rhs: &Self) -> Self {
        assert_eq!(self.cols, rhs.rows);
        let mut m = Self::zeros(self.rows, rhs.cols);
        for i in 0..self.rows {
            for j in 0..rhs.cols {
                let mut acc = 0.0;
                for k in 0..self.cols {
                    acc += self[i][k] * rhs[k][j];
                }
                m[i][j] = acc;
            }
        }
        m
    }

    /// Gauss-Jordan elimination with partial pivoting, matching Audacity's `InvertMatrix`.
    pub fn invert(&self) -> Option<Self> {
        assert_eq!(self.rows, self.cols);
        let n = self.rows;
        let mut m = self.clone();
        let mut inv = Self::identity(n);

        for i in 0..n {
            let mut absmax = 0.0;
            let mut argmax = 0;

            for j in i..n {
                let a = m[j][i].abs();
                if a > absmax {
                    absmax = a;
                    argmax = j;
                }
            }

            if absmax == 0.0 {
                return None;
            }

            if i != argmax {
                m.swap_rows(i, argmax);
                inv.swap_rows(i, argmax);
            }

            let factor = 1.0 / m[i][i];
            m[i] = &m[i] * factor;
            inv[i] = &inv[i] * factor;

            for j in 0..n {
                if j == i {
                    continue;
                }
                if m[j][i].abs() > 0.0 {
                    let f = m[j][i];
                    for k in 0..n {
                        let mi = m[i][k];
                        let invi = inv[i][k];
                        m[j][k] -= mi * f;
                        inv[j][k] -= invi * f;
                    }
                }
            }
        }

        Some(inv)
    }
}

impl Index<usize> for Matrix {
    type Output = Vector;
    #[inline]
    fn index(&self, row: usize) -> &Self::Output {
        &self.data[row]
    }
}

impl IndexMut<usize> for Matrix {
    #[inline]
    fn index_mut(&mut self, row: usize) -> &mut Self::Output {
        &mut self.data[row]
    }
}
