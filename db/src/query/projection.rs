use std::vec::IntoIter;

use super::{Column, Expr, SqlValue, Statement, expression::Node};
use crate::{Error, Value};
use sealed::Sealed;

/// A column, SQL expression, or tuple of projections that determines the Rust row type.
pub trait Projection: Sealed<Self::Output> {
    type Output;
}

#[derive(Clone, Debug)]
pub struct Item {
    node: Node,
    alias: Option<&'static str>,
}

impl Item {
    pub(super) fn write<'a>(out: &mut Statement<'a>, item: &'a Self) {
        item.node.write(out);
        if let Some(alias) = item.alias {
            out.alias(alias);
        }
    }
}

mod sealed {
    use super::*;

    pub trait Sealed<T> {
        fn append(self, items: &mut Vec<Item>);
        fn decode(values: &mut IntoIter<Value>) -> Result<T, Error>;
    }
}

impl<T: SqlValue> Projection for Expr<T> {
    type Output = T;
}

impl<T: SqlValue> Sealed<T> for Expr<T> {
    fn append(self, items: &mut Vec<Item>) {
        items.push(Item {
            node: self.node,
            alias: self.alias,
        });
    }

    fn decode(values: &mut IntoIter<Value>) -> Result<T, Error> {
        let value = values
            .next()
            .ok_or_else(|| Error::input("missing projected SQLite column"))?;
        T::from_value(value)
    }
}

impl<T: SqlValue> Projection for Column<T> {
    type Output = T;
}

impl<T: SqlValue> Sealed<T> for Column<T> {
    fn append(self, items: &mut Vec<Item>) {
        Expr::from(self).append(items);
    }

    fn decode(values: &mut IntoIter<Value>) -> Result<T, Error> {
        Expr::<T>::decode(values)
    }
}

macro_rules! tuple_projection {
    ($($element:ident : $index:tt),+) => {
        impl<$($element: Projection),+> Projection for ($($element,)+) {
            type Output = ($($element::Output,)+);
        }

        impl<$($element: Projection),+> Sealed<($($element::Output,)+)> for ($($element,)+) {
            fn append(self, items: &mut Vec<Item>) {
                $(self.$index.append(items);)+
            }

            fn decode(values: &mut IntoIter<Value>) -> Result<<Self as Projection>::Output, Error> {
                Ok(($($element::decode(values)?,)+))
            }
        }
    };
}

tuple_projection!(A:0, B:1);
tuple_projection!(A:0, B:1, C:2);
tuple_projection!(A:0, B:1, C:2, D:3);
tuple_projection!(A:0, B:1, C:2, D:3, E:4);
tuple_projection!(A:0, B:1, C:2, D:3, E:4, F:5);
tuple_projection!(A:0, B:1, C:2, D:3, E:4, F:5, G:6);
tuple_projection!(A:0, B:1, C:2, D:3, E:4, F:5, G:6, H:7);
