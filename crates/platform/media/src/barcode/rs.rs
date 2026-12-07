use alloc::{vec, vec::Vec};

fn mul(mut x: u8, mut y: u8) -> u8 {
    let mut out = 0;
    while y != 0 {
        if y & 1 != 0 {
            out ^= x;
        }
        x = (x << 1) ^ if x & 128 != 0 { 0x1d } else { 0 };
        y >>= 1;
    }
    out
}

fn pow(mut value: u8, mut exponent: usize) -> u8 {
    let mut product = 1;
    while exponent != 0 {
        if exponent & 1 != 0 {
            product = mul(product, value);
        }
        value = mul(value, value);
        exponent >>= 1;
    }
    product
}

fn evaluate(values: impl IntoIterator<Item = u8>, point: u8) -> u8 {
    values
        .into_iter()
        .fold(0, |result, value| mul(result, point) ^ value)
}

/// Reed-Solomon QR field polynomial is x^8+x^4+x^3+x^2+1.
pub(super) fn repair(data: &mut [u8], parity: usize) -> Option<()> {
    if parity == 0 || parity >= data.len() || data.len() > 255 {
        return None;
    }
    let syndrome = (0..parity)
        .map(|index| evaluate(data.iter().copied(), pow(2, index)))
        .collect::<Vec<_>>();
    if syndrome.iter().all(|&value| value == 0) {
        return Some(());
    }
    let mut locator = vec![0; parity + 1];
    locator[0] = 1;
    let mut previous = locator.clone();
    let (mut degree, mut gap, mut scale) = (0, 1, 1);
    for (index, &observed) in syndrome.iter().enumerate() {
        let discrepancy = (1..=degree).fold(observed, |value, term| {
            value ^ mul(locator[term], syndrome[index - term])
        });
        if discrepancy == 0 {
            gap += 1;
            continue;
        }
        let before = locator.clone();
        let correction = mul(discrepancy, pow(scale, 254));
        for term in gap..=parity {
            locator[term] ^= mul(previous[term - gap], correction);
        }
        if 2 * degree <= index {
            degree = index + 1 - degree;
            previous = before;
            scale = discrepancy;
            gap = 1;
        } else {
            gap += 1;
        }
    }
    if degree == 0 || degree * 2 > parity {
        return None;
    }
    let positions = (0..data.len())
        .filter(|&position| {
            let point = pow(2, 255 - (data.len() - 1 - position));
            evaluate(locator[..=degree].iter().rev().copied(), point) == 0
        })
        .collect::<Vec<_>>();
    if positions.len() != degree {
        return None;
    }
    // Recover magnitudes from the first syndromes using the located symbol positions.
    let mut system = (0..degree)
        .map(|row| {
            positions
                .iter()
                .map(|&index| pow(2, ((data.len() - 1 - index) * row) % 255))
                .chain([syndrome[row]])
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    for col in 0..degree {
        let pivot = (col..degree).find(|&row| system[row][col] != 0)?;
        system.swap(pivot, col);
        let inverse = pow(system[col][col], 254);
        for value in &mut system[col][col..] {
            *value = mul(*value, inverse);
        }
        for row in 0..degree {
            if row == col {
                continue;
            }
            let multiple = system[row][col];
            for entry in col..=degree {
                system[row][entry] ^= mul(system[col][entry], multiple);
            }
        }
    }
    for (index, value) in positions.into_iter().zip(system) {
        data[index] ^= value[degree];
    }
    (0..parity)
        .all(|index| evaluate(data.iter().copied(), pow(2, index)) == 0)
        .then_some(())
}
