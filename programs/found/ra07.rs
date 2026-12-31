// HIGH (wrong accept): Flow::fits_trait fails open (`return true`) when g.lives.len() + g.types.len() > MAX_LIVES (60).
// With 32 lifetimes + 32 type params = 64 > 60, trait `StaticTr: 'static` is bypassed completely.
// rustc --edition 2024 refuses (E0478). tovi36 accepts.
trait StaticTr: 'static {}
struct Big<'l0,'l1,'l2,'l3,'l4,'l5,'l6,'l7,'l8,'l9,'l10,'l11,'l12,'l13,'l14,'l15,'l16,'l17,'l18,'l19,'l20,'l21,'l22,'l23,'l24,'l25,'l26,'l27,'l28,'l29,'l30,'l31,
           T0,T1,T2,T3,T4,T5,T6,T7,T8,T9,T10,T11,T12,T13,T14,T15,T16,T17,T18,T19,T20,T21,T22,T23,T24,T25,T26,T27,T28,T29,T30,T31>(
    &'l0 (), &'l1 (), &'l2 (), &'l3 (), &'l4 (), &'l5 (), &'l6 (), &'l7 (),
    &'l8 (), &'l9 (), &'l10 (), &'l11 (), &'l12 (), &'l13 (), &'l14 (), &'l15 (),
    &'l16 (), &'l17 (), &'l18 (), &'l19 (), &'l20 (), &'l21 (), &'l22 (), &'l23 (),
    &'l24 (), &'l25 (), &'l26 (), &'l27 (), &'l28 (), &'l29 (), &'l30 (), &'l31 (),
    T0,T1,T2,T3,T4,T5,T6,T7,T8,T9,T10,T11,T12,T13,T14,T15,T16,T17,T18,T19,T20,T21,T22,T23,T24,T25,T26,T27,T28,T29,T30,T31
);
impl<'l0,'l1,'l2,'l3,'l4,'l5,'l6,'l7,'l8,'l9,'l10,'l11,'l12,'l13,'l14,'l15,'l16,'l17,'l18,'l19,'l20,'l21,'l22,'l23,'l24,'l25,'l26,'l27,'l28,'l29,'l30,'l31,
     T0,T1,T2,T3,T4,T5,T6,T7,T8,T9,T10,T11,T12,T13,T14,T15,T16,T17,T18,T19,T20,T21,T22,T23,T24,T25,T26,T27,T28,T29,T30,T31>
StaticTr for Big<'l0,'l1,'l2,'l3,'l4,'l5,'l6,'l7,'l8,'l9,'l10,'l11,'l12,'l13,'l14,'l15,'l16,'l17,'l18,'l19,'l20,'l21,'l22,'l23,'l24,'l25,'l26,'l27,'l28,'l29,'l30,'l31,
     T0,T1,T2,T3,T4,T5,T6,T7,T8,T9,T10,T11,T12,T13,T14,T15,T16,T17,T18,T19,T20,T21,T22,T23,T24,T25,T26,T27,T28,T29,T30,T31> {}
fn main() {}
