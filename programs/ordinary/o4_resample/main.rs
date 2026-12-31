// Readings of sensors with time stamps, gathered into buckets of time by aggregators of one's choice.
mod agg;
mod reading;
mod series;

use agg::{Aggregate, Count, First, Last, Max, Mean, Min, Percentile, Spread, Sum};
use reading::{ParseError, Reading, Stamp};
use series::{Fill, FromFill, Series};

const LOG: &str = "\
2026-03-01T00:00:05 temp 18.5
2026-03-01T00:00:35 temp 18.7
2026-03-01T00:01:10 temp 19.1
2026-03-01T00:01:10 humidity 41
2026-03-01T00:01:50 temp 19.0
2026-03-01T00:02:15 humidity 43.5
2026-03-01T00:04:59 temp 21.25
2026-03-01T00:05:00 temp 21.5
2026-03-01T00:05:01 humidity 40
2026-03-01T00:09:30 temp 17
2026-03-01T23:59:59 temp -3.5
2026-03-02T00:00:00 temp -4
";

fn show<A: Aggregate>(name: &str, series: &Series, every: u64, fill: Fill, agg: A)
where
    A::Output: std::fmt::Display + FromFill,
{
    let cells: Vec<String> = series.resample(every, fill, agg).map(|(at, v)| match v {
        Some(v) => format!("{}={v:.2}", at.clock()),
        None => format!("{}=-", at.clock()),
    }).collect();
    println!("{name:<8} {}", cells.join(" "));
}

fn main() -> Result<(), ParseError> {
    let readings: Vec<Reading<'_>> = LOG.lines().map(Reading::parse).collect::<Result<_, _>>()?;
    println!("{} readings from {} to {}", readings.len(), readings[0].at, readings[readings.len() - 1].at);
    let temp = Series::of(&readings, "temp");
    let humidity = Series::of(&readings, "humidity");
    let early = temp.until("2026-03-01T00:10:00".parse()?);
    println!("temp: {} points, {} early; humidity: {}; pressure: {}", temp.len(), early.len(), humidity.len(), Series::of(&readings, "pressure").len());

    show("mean", &early, 60, Fill::Gap, Mean::default());
    show("mean ff", &early, 60, Fill::Forward, Mean::default());
    show("mean 0", &early, 60, Fill::With(0.0), Mean::default());
    show("count", &early, 120, Fill::Gap, Count::default());
    show("sum", &early, 120, Fill::Skip, Sum::default());
    show("min", &early, 300, Fill::Gap, Min::default());
    show("max", &early, 300, Fill::Gap, Max::default());
    show("first", &early, 300, Fill::Gap, First::default());
    show("last", &early, 300, Fill::Gap, Last::default());
    show("spread", &early, 300, Fill::Gap, Spread::default());
    show("median", &early, 600, Fill::Gap, Percentile::new(50));
    show("p90", &early, 600, Fill::Gap, Percentile::new(90));
    show("humid", &humidity, 90, Fill::Forward, Last::default());

    let both = early.resample(300, Fill::Gap, (Min::default(), Max::default()));
    println!("{:?}", both.map(|(at, v)| (at.clock(), v)).collect::<Vec<_>>());
    let stats = temp.resample(86_400, Fill::Gap, (Count::default(), (Mean::default(), Spread::default())));
    for (day, value) in stats {
        if let Some((n, (mean, spread))) = value {
            println!("{}: {n} readings, mean {mean:.3}, spread {spread:.2}", day.date());
        }
    }
    let hot = temp.resample(60, Fill::Skip, Max::default()).filter(|(_, v)| v.is_some_and(|v| v > 19.0)).map(|(at, _)| at.clock()).collect::<Vec<_>>();
    println!("minutes above 19: {hot:?}");
    println!("{:?}", Series::of(&[], "temp").resample(60, Fill::Forward, Mean::default()).count());

    for bad in ["2026-03-01T00:00:05 temp", "2026-13-01T00:00:05 temp 1", "2026-02-30T00:00:05 temp 1", "2026-03-01 00:00:05 temp 1", "2026-03-01T24:00:00 temp 1", "2026-03-01T00:00:05 temp warm", "2026-03-01T00:00:05  temp 1 2", ""] {
        match Reading::parse(bad) {
            Ok(r) => println!("{bad:?}: {r:?}"),
            Err(e) => println!("{bad:?}: {e}"),
        }
    }
    for text in ["1970-01-01T00:00:00", "2000-02-29T12:30:45", "2026-12-31T23:59:59", "2100-03-01T00:00:00"] {
        let stamp: Stamp = text.parse()?;
        println!("{text} = {} = {stamp} (day {} of the week)", stamp.0, stamp.weekday());
    }
    let err = "1900-01-01T00:00:00".parse::<Stamp>().unwrap_err();
    println!("{err} / {err:?}");
    "not a time".parse::<Stamp>()?;
    println!("never printed");
    Ok(())
}
