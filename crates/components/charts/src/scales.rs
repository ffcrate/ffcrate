use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
use core::f64::consts::{LN_2, PI, TAU};

use ffcrate::{DateTime, DateTimeFormat, TemporalRange};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Domain {
    min: f64,
    max: f64,
}

impl Domain {
    pub const UNIT: Self = Self { min: 0.0, max: 1.0 };

    pub fn new(min: f64, max: f64) -> Option<Self> {
        (min.is_finite() && max > min && (max - min).is_finite()).then_some(Self { min, max })
    }

    pub fn date_time(range: TemporalRange<DateTime>) -> Self {
        let min = range.start().civil_seconds() as f64;
        let max = range.end().civil_seconds() as f64;
        Self::new(min, max).unwrap_or(Self {
            min,
            max: min + 1.0,
        })
    }

    pub const fn min(self) -> f64 {
        self.min
    }
    pub const fn max(self) -> f64 {
        self.max
    }
    pub fn span(self) -> f64 {
        self.max - self.min
    }
    pub fn contains(self, n: f64) -> bool {
        n >= self.min && n <= self.max
    }
    pub fn intersection(self, other: Self) -> Option<Self> {
        Self::new(self.min.max(other.min), self.max.min(other.max))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Scale {
    #[default]
    Linear,
    Log,
}

impl Scale {
    pub(crate) fn accepts(self, value: f64) -> bool {
        value.is_finite() && (self == Self::Linear || value > 0.0)
    }

    pub fn unit(self, domain: Domain, value: f64) -> Option<f64> {
        if !self.accepts(domain.min) || !self.accepts(value) {
            return None;
        }
        let ratio = match self {
            Self::Linear => (value - domain.min) / domain.span(),
            Self::Log => {
                let start = log(domain.min);
                (log(value) - start) / (log(domain.max) - start)
            }
        };
        ratio.is_finite().then_some(ratio)
    }

    pub fn value(self, domain: Domain, fraction: f64) -> Option<f64> {
        if !self.accepts(domain.min) || !fraction.is_finite() {
            return None;
        }
        let value = match self {
            Self::Linear => domain.min + fraction * domain.span(),
            Self::Log => exp(log(domain.min) + fraction * (log(domain.max) - log(domain.min))),
        };
        self.accepts(value).then_some(value)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub enum AxisFormat<'a> {
    #[default]
    Auto,
    Number {
        decimals: u8,
        suffix: &'a str,
    },
    Percent,
    Categories(&'a [&'a str]),
    DateTime {
        format: DateTimeFormat,
        show_date: bool,
    },
}

impl AxisFormat<'_> {
    pub fn format(self, value: f64) -> String {
        match self {
            Self::Auto => number(value),
            Self::Number { decimals, suffix } => {
                format!("{:.*}{suffix}", usize::from(decimals.min(10)), value)
            }
            Self::Percent => format!("{:.1}%", value * 100.0),
            Self::Categories(labels) if value >= 0.0 && value % 1.0 == 0.0 => labels
                .get(value as usize)
                .map_or_else(|| number(value), |label| (*label).into()),
            Self::Categories(_) => number(value),
            Self::DateTime { format, show_date } => {
                let date = (value >= 0.0)
                    .then(|| DateTime::from_civil_seconds(value as u64))
                    .flatten();
                date.map_or_else(
                    || number(value),
                    |date| {
                        if show_date {
                            format.date_time(date)
                        } else {
                            format.time(date.time)
                        }
                    },
                )
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Axis<'a> {
    pub title: &'a str,
    pub domain: Option<Domain>,
    pub scale: Scale,
    pub format: AxisFormat<'a>,
    pub ticks: u8,
}

impl Default for Axis<'_> {
    fn default() -> Self {
        Self {
            title: "",
            domain: None,
            scale: Scale::Linear,
            format: AxisFormat::Auto,
            ticks: 5,
        }
    }
}

impl<'a> Axis<'a> {
    pub fn title(mut self, value: &'a str) -> Self {
        self.title = value;
        self
    }
    pub fn domain(mut self, value: Domain) -> Self {
        self.domain = Some(value);
        self
    }
    pub fn scale(mut self, value: Scale) -> Self {
        self.scale = value;
        self
    }
    pub fn format(mut self, value: AxisFormat<'a>) -> Self {
        self.format = value;
        self
    }
    pub fn ticks(mut self, value: u8) -> Self {
        self.ticks = value.clamp(2, 20);
        self
    }

    pub fn categories(names: &'a [&'a str]) -> Self {
        let end = (names.len() as f64 - 0.5).max(0.5);
        Self::default()
            .domain(Domain::new(-0.5, end).unwrap())
            .format(AxisFormat::Categories(names))
    }

    pub(crate) fn ticks_for(self, domain: Domain, max_labels: usize) -> Vec<f64> {
        let count = usize::from(self.ticks.clamp(2, 20)).min(max_labels.max(2));
        if let AxisFormat::Categories(labels) = self.format {
            let start = domain.min.max(0.0) as usize;
            let end = (domain.max.max(0.0) as usize)
                .saturating_add(1)
                .min(labels.len());
            let stride = end.saturating_sub(start).div_ceil(count).max(1);
            return (start..end)
                .step_by(stride)
                .map(|i| i as f64)
                .filter(|v| domain.contains(*v))
                .collect();
        }
        if self.scale == Scale::Log {
            let mut power = 1.0;
            while power > domain.min && power / 10.0 > 0.0 {
                power /= 10.0;
            }
            while power * 10.0 <= domain.min && (power * 10.0).is_finite() {
                power *= 10.0;
            }
            let mut values = Vec::new();
            while power <= domain.max && power.is_finite() {
                if power >= domain.min {
                    values.push(power);
                }
                power *= 10.0;
            }
            if values.len() < 2 {
                return alloc::vec![domain.min, domain.max];
            }
            let stride = values.len().div_ceil(count).max(1);
            return values.into_iter().step_by(stride).collect();
        }
        let target = domain.span() / (count.saturating_sub(1).max(1) as f64);
        let step = if matches!(self.format, AxisFormat::DateTime { .. }) {
            [
                1., 5., 15., 30., 60., 300., 900., 1800., 3600., 7200., 14400., 28800., 43200.,
                86400., 172800., 604800., 1209600., 2419200.,
            ]
            .into_iter()
            .find(|n| *n >= target)
            .unwrap_or_else(|| nice(target))
        } else {
            nice(target)
        };
        let scaled = domain.min / step;
        let start = ceil(scaled) * step;
        let values: Vec<_> = (0..=count + 2)
            .map(|i| start + step * i as f64)
            .take_while(|value| *value <= domain.max + step * 1e-9)
            .filter(|v| v.is_finite() && *v >= domain.min - step * 1e-9)
            .map(|v| if v.abs() < step * 1e-9 { 0.0 } else { v })
            .collect();
        if values.len() < 2 {
            alloc::vec![domain.min, domain.max]
        } else {
            values
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Extent {
    low: f64,
    high: f64,
}

impl Default for Extent {
    fn default() -> Self {
        Self {
            low: f64::INFINITY,
            high: f64::NEG_INFINITY,
        }
    }
}

impl Extent {
    pub(crate) fn add(&mut self, value: f64, scale: Scale) {
        if scale.accepts(value) {
            self.low = self.low.min(value);
            self.high = self.high.max(value);
        }
    }

    pub(crate) fn domain(self, scale: Scale) -> Domain {
        if let Some(domain) = Domain::new(self.low, self.high) {
            return domain;
        }
        if self.low.is_finite() {
            let domain = match scale {
                Scale::Linear => {
                    let offset = (self.low.abs() * 0.05).max(1.0);
                    Domain::new(self.low - offset, self.low + offset)
                }
                Scale::Log => Domain::new((self.low / 2.0).max(f64::MIN_POSITIVE), self.low * 2.0),
            };
            if let Some(domain) = domain {
                return domain;
            }
        }
        if scale == Scale::Log {
            Domain {
                min: 1.0,
                max: 10.0,
            }
        } else {
            Domain::UNIT
        }
    }
}

pub(crate) fn ceil(value: f64) -> f64 {
    let fraction = value % 1.0;
    value - fraction + if fraction > 0.0 { 1.0 } else { 0.0 }
}

fn nice(value: f64) -> f64 {
    if !value.is_finite() || value <= 0.0 {
        return 1.0;
    }
    let mut unit = 1.0;
    while unit * 10.0 < value && (unit * 10.0).is_finite() {
        unit *= 10.0;
    }
    while unit > value && unit / 10.0 > 0.0 {
        unit /= 10.0;
    }
    let ratio = value / unit;
    let result = (if ratio <= 1.0 {
        1.0
    } else if ratio <= 2.0 {
        2.0
    } else if ratio <= 5.0 {
        5.0
    } else {
        10.0
    }) * unit;
    if result.is_finite() { result } else { value }
}

pub(crate) fn number(value: f64) -> String {
    if !value.is_finite() {
        return "—".into();
    }
    if value == 0.0 {
        return "0".into();
    }
    if value.abs() >= 10_000_000.0 || value.abs() < 0.001 {
        return format!("{value:.2e}");
    }
    if value % 1.0 == 0.0 {
        return value.to_string();
    }
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').into()
}

fn log(value: f64) -> f64 {
    let (value, adjust) = if value < f64::MIN_POSITIVE {
        (value * 4_503_599_627_370_496.0, -52)
    } else {
        (value, 0)
    };
    let bits = value.to_bits();
    let power = (bits >> 52) as i32 - 1023 + adjust;
    let mantissa = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | (1023_u64 << 52));
    let f = (mantissa - 1.0) / (mantissa + 1.0);
    let mut term = f;
    let mut sum = 0.0;
    for i in 0..12 {
        sum += term / f64::from(2 * i + 1);
        term *= f * f;
    }
    2.0 * sum + f64::from(power) * LN_2
}

fn exp(value: f64) -> f64 {
    let exponent = (value / LN_2) as i32;
    let remainder = value - f64::from(exponent) * LN_2;
    let mut term = 1.0;
    let mut sum = 1.0;
    for i in 1..=16 {
        term *= remainder / f64::from(i);
        sum += term;
    }
    if (-1022..=1023).contains(&exponent) {
        sum * f64::from_bits(((exponent + 1023) as u64) << 52)
    } else if (-1074..-1022).contains(&exponent) {
        sum * f64::from_bits(1_u64 << (exponent + 1074))
    } else if exponent < -1074 {
        0.0
    } else {
        f64::INFINITY
    }
}

pub(crate) fn sin_cos(angle: f64) -> (f32, f32) {
    let mut x = (angle % TAU + TAU) % TAU;
    if x > PI {
        x -= TAU;
    }
    let mut cos_sign = 1.0;
    if x.abs() > PI / 2.0 {
        cos_sign = -1.0;
        x = x.signum() * PI - x;
    }
    let x2 = x * x;
    let mut sin = x;
    let mut cos = 1.0;
    let (mut si, mut co) = (x, 1.0);
    for n in 1..=8 {
        si *= -x2 / f64::from(2 * n * (2 * n + 1));
        co *= -x2 / f64::from(2 * n * (2 * n - 1));
        sin += si;
        cos += co;
    }
    (sin as f32, (cos * cos_sign) as f32)
}
