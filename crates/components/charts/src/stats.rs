use alloc::{string::String, vec, vec::Vec};
use core::fmt;

use crate::{BoxSample, Domain, Sample};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatsError {
    TooFewSamples,
    InvalidBinCount,
    InvalidNumber,
    InvalidSubgroups,
    NegativeWeight,
}

impl fmt::Display for StatsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooFewSamples => "There are too few observations.",
            Self::InvalidBinCount => "Use between 1 and 1024 bins.",
            Self::InvalidNumber => "The calculation requires finite observations and results.",
            Self::InvalidSubgroups => {
                "Use at least two subgroups of equal size, with 2 to 10 observations each."
            }
            Self::NegativeWeight => "Contributions must be nonnegative.",
        })
    }
}

impl core::error::Error for StatsError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HistogramBin {
    pub start: f64,
    pub end: f64,
    pub count: usize,
}

pub struct Histogram {
    domain: Domain,
    bins: Vec<HistogramBin>,
    pub excluded: usize,
}

impl Histogram {
    pub fn new(values: &[f64], count: usize, domain: Option<Domain>) -> Result<Self, StatsError> {
        if !(1..=1024).contains(&count) {
            return Err(StatsError::InvalidBinCount);
        }
        let valid: Vec<_> = values.iter().copied().filter(|n| n.is_finite()).collect();
        let domain = match domain {
            Some(domain) => domain,
            None => fitting(&valid)?,
        };
        let span = domain.span();
        let mut counts = vec![0; count];
        let mut excluded = values.len() - valid.len();
        for value in valid {
            if domain.contains(value) {
                let index = ((value - domain.min()) / span * count as f64) as usize;
                counts[index.min(count - 1)] += 1;
            } else {
                excluded += 1;
            }
        }
        let boundary = |index| domain.min() + span * (index as f64 / count as f64);
        let bins = counts
            .into_iter()
            .enumerate()
            .map(|(index, count)| HistogramBin {
                start: boundary(index),
                end: boundary(index + 1),
                count,
            })
            .collect();
        Ok(Self {
            domain,
            bins,
            excluded,
        })
    }
    pub fn bins(&self) -> &[HistogramBin] {
        &self.bins
    }
    pub fn domain(&self) -> Domain {
        self.domain
    }
    pub fn samples(&self) -> Vec<Sample> {
        self.bins
            .iter()
            .map(|bin| Sample::new(bin.start + (bin.end - bin.start) / 2.0, bin.count as f64))
            .collect()
    }
}

#[derive(Clone, Copy)]
pub struct ParetoReason<'a> {
    pub label: &'a str,
    pub value: f64,
}

pub struct Pareto {
    labels: Vec<String>,
    pub bars: Vec<Sample>,
    /// Cumulative share from 0.0 to 1.0, for a percentage axis.
    pub cumulative: Vec<Sample>,
}

impl Pareto {
    pub fn new(input: &[ParetoReason<'_>]) -> Result<Self, StatsError> {
        if input.is_empty() {
            return Err(StatsError::TooFewSamples);
        }
        if input.iter().any(|row| !row.value.is_finite()) {
            return Err(StatsError::InvalidNumber);
        }
        if input.iter().any(|row| row.value < 0.0) {
            return Err(StatsError::NegativeWeight);
        }
        let mut order: Vec<_> = input.iter().enumerate().collect();
        order.sort_by(|(_, a), (_, b)| b.value.total_cmp(&a.value));
        let total: f64 = input.iter().map(|row| row.value).sum();
        if !total.is_finite() {
            return Err(StatsError::InvalidNumber);
        }
        let mut share = 0.0;
        let mut result = Self {
            labels: Vec::new(),
            bars: Vec::new(),
            cumulative: Vec::new(),
        };
        for (rank, (index, row)) in order.into_iter().enumerate() {
            let x = rank as f64;
            if total > 0.0 {
                share += row.value / total;
            }
            if rank + 1 == input.len() && total > 0.0 {
                share = 1.0;
            }
            result.labels.push(row.label.into());
            result
                .bars
                .push(Sample::new(x, row.value).key(index as u64));
            result
                .cumulative
                .push(Sample::new(x, share.clamp(0.0, 1.0)).key(index as u64));
        }
        Ok(result)
    }

    pub fn labels(&self) -> Vec<&str> {
        self.labels.iter().map(String::as_str).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlLimits {
    pub lower: f64,
    pub center: f64,
    pub upper: f64,
}

impl ControlLimits {
    fn around(center: f64, radius: f64) -> Self {
        Self {
            lower: center - radius,
            center,
            upper: center + radius,
        }
    }
}

pub struct ControlSeries {
    pub values: Vec<Sample>,
    pub limits: ControlLimits,
    pub ranges: Vec<Sample>,
    pub range_limits: ControlLimits,
}

impl ControlSeries {
    /// Individuals and moving ranges of two consecutive observations.
    pub fn individuals(values: &[f64]) -> Result<Self, StatsError> {
        if values.len() < 2 {
            return Err(StatsError::TooFewSamples);
        }
        let center = average(values)?;
        let ranges: Vec<_> = values
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .collect();
        let range_center = average(&ranges)?;
        Self::finish(
            values,
            &ranges,
            1,
            ControlLimits::around(center, 3.0 * range_center / 1.128),
            ControlLimits {
                lower: 0.0,
                center: range_center,
                upper: 3.267 * range_center,
            },
        )
    }

    /// X-bar and R charts for equal-sized subgroups.
    pub fn subgroups(groups: &[&[f64]]) -> Result<Self, StatsError> {
        let size = groups.first().map_or(0, |group| group.len());
        if groups.len() < 2
            || !(2..=10).contains(&size)
            || groups.iter().any(|group| group.len() != size)
        {
            return Err(StatsError::InvalidSubgroups);
        }
        // Standard X-bar/R factors A2, D3 and D4 for subgroup sizes 2–10.
        let (a2, d3, d4) = [
            (1.880, 0.000, 3.267),
            (1.023, 0.000, 2.574),
            (0.729, 0.000, 2.282),
            (0.577, 0.000, 2.114),
            (0.483, 0.000, 2.004),
            (0.419, 0.076, 1.924),
            (0.373, 0.136, 1.864),
            (0.337, 0.184, 1.816),
            (0.308, 0.223, 1.777),
        ][size - 2];
        let mut means = Vec::with_capacity(groups.len());
        let mut ranges = Vec::with_capacity(groups.len());
        for group in groups {
            means.push(average(group)?);
            let (min, max) = extent(group);
            ranges.push(max - min);
        }
        let center = average(&means)?;
        let range_center = average(&ranges)?;
        Self::finish(
            &means,
            &ranges,
            0,
            ControlLimits::around(center, a2 * range_center),
            ControlLimits {
                lower: d3 * range_center,
                center: range_center,
                upper: d4 * range_center,
            },
        )
    }

    fn finish(
        values: &[f64],
        ranges: &[f64],
        offset: usize,
        limits: ControlLimits,
        range_limits: ControlLimits,
    ) -> Result<Self, StatsError> {
        if [
            limits.lower,
            limits.upper,
            range_limits.lower,
            range_limits.upper,
        ]
        .iter()
        .any(|n| !n.is_finite())
        {
            return Err(StatsError::InvalidNumber);
        }
        let samples = |values: &[f64], offset| {
            values
                .iter()
                .enumerate()
                .map(|(index, &value)| Sample::new((index + offset) as f64, value))
                .collect()
        };
        Ok(Self {
            values: samples(values, 0),
            limits,
            ranges: samples(ranges, offset),
            range_limits,
        })
    }
}

impl BoxSample {
    /// Linear percentile interpolation and Tukey whiskers. The observations
    /// outside the returned whiskers can be rendered with a scatter series.
    pub fn from_observations(x: f64, observations: &[f64]) -> Result<Self, StatsError> {
        let values = ordered(observations, 1)?;
        let a = quantile(&values, 0.25);
        let b = quantile(&values, 0.50);
        let c = quantile(&values, 0.75);
        let reach = (c - a) * 1.5;
        let lower = values.partition_point(|value| *value < a - reach);
        let upper = values
            .partition_point(|value| *value <= c + reach)
            .saturating_sub(1);
        Ok(Self::new(x, values[lower], a, b, c, values[upper]))
    }
}

/// Estimate a profile with a triangular kernel. Each pair contains Y and
/// density. Use the same bandwidth for profiles that need comparable smoothing.
pub fn violin_density(
    observations: &[f64],
    bins: usize,
    bandwidth: Option<f64>,
) -> Result<Vec<(f64, f64)>, StatsError> {
    if !(2..=1024).contains(&bins) {
        return Err(StatsError::InvalidBinCount);
    }
    let values = ordered(observations, 2)?;
    let (min, max) = (values[0], values[values.len() - 1]);
    let bandwidth = bandwidth.unwrap_or_else(|| ((max - min) / 8.0).max(1e-6));
    let domain = Domain::new(min - bandwidth, max + bandwidth)
        .filter(|_| bandwidth > 0.0)
        .ok_or(StatsError::InvalidNumber)?;
    let mut result = Vec::with_capacity(bins);
    for index in 0..bins {
        let value = domain.min() + domain.span() * index as f64 / (bins - 1) as f64;
        let left = values.partition_point(|n| *n < value - bandwidth);
        let right = values.partition_point(|n| *n <= value + bandwidth);
        let mass: f64 = values[left..right]
            .iter()
            .map(|n| (1.0 - (n - value).abs() / bandwidth).max(0.0))
            .sum();
        result.push((value, (mass / values.len() as f64) / bandwidth));
    }
    Ok(result)
}

fn quantile(ordered: &[f64], fraction: f64) -> f64 {
    let at = fraction * ordered.len().saturating_sub(1) as f64;
    let left = at as usize;
    let t = at - left as f64;
    ordered[left] * (1.0 - t) + ordered[(left + 1).min(ordered.len() - 1)] * t
}

fn ordered(values: &[f64], count: usize) -> Result<Vec<f64>, StatsError> {
    if values.len() < count {
        return Err(StatsError::TooFewSamples);
    }
    if values.iter().any(|n| !n.is_finite()) {
        return Err(StatsError::InvalidNumber);
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable_by(f64::total_cmp);
    Ok(sorted)
}

fn average(values: &[f64]) -> Result<f64, StatsError> {
    if values.iter().any(|n| !n.is_finite()) {
        return Err(StatsError::InvalidNumber);
    }
    let count = values.len() as f64;
    let mean: f64 = values.iter().map(|n| n / count).sum();
    if mean.is_finite() {
        Ok(mean)
    } else {
        Err(StatsError::InvalidNumber)
    }
}

fn extent(values: &[f64]) -> (f64, f64) {
    values
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &value| {
            (a.min(value), b.max(value))
        })
}

fn fitting(values: &[f64]) -> Result<Domain, StatsError> {
    if values.is_empty() {
        return Err(StatsError::TooFewSamples);
    }
    let (min, max) = extent(values);
    let radius = (min.abs() * 0.05).max(0.5);
    let domain = if min == max {
        Domain::new(min - radius, max + radius)
    } else {
        Domain::new(min, max)
    };
    domain.ok_or(StatsError::InvalidNumber)
}

pub(crate) fn sqrt(value: f64) -> f64 {
    if value <= 0.0 || !value.is_finite() {
        return 0.0;
    }
    let mut estimate = f64::from_bits((value.to_bits() >> 1) + (1023_u64 << 51));
    for _ in 0..5 {
        estimate = (estimate + value / estimate) * 0.5;
    }
    estimate
}
