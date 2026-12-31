//! Historical sun prices returned by the node as `timestamp:price` pairs.

use crate::{Error, Result};

/// One price that took effect at a chain timestamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PricePoint {
    /// Unix time in milliseconds when this price took effect. Zero is the initial price.
    pub timestamp_ms: i64,
    /// Price in sun. The quantity being priced is defined by the method that returned it.
    pub price_sun: i64,
}

/// A node's historical price schedule, oldest point first.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PriceSchedule {
    /// Price changes in the order returned by the node.
    pub points: Vec<PricePoint>,
}

impl PriceSchedule {
    pub(crate) fn latest_sun(&self) -> Result<i64> {
        self.points
            .last()
            .map(|p| p.price_sun)
            .ok_or_else(|| Error::malformed("empty price schedule"))
    }

    pub(crate) fn parse(text: &str) -> Result<Self> {
        if text.is_empty() {
            return Err(Error::malformed("empty price schedule"));
        }
        let mut points = Vec::new();
        for item in text.split(',') {
            let (timestamp, price) = item
                .split_once(':')
                .ok_or_else(|| Error::malformed("price schedule entry is missing a colon"))?;
            let timestamp_ms = timestamp.parse::<i64>().map_err(Error::malformed)?;
            let price_sun = price.parse::<i64>().map_err(Error::malformed)?;
            if timestamp_ms < 0 || price_sun < 0 {
                return Err(Error::malformed("negative price schedule value"));
            }
            if points
                .last()
                .is_some_and(|previous: &PricePoint| previous.timestamp_ms > timestamp_ms)
            {
                return Err(Error::malformed("price timestamps must not decrease"));
            }
            points.push(PricePoint { timestamp_ms, price_sun });
        }
        Ok(Self { points })
    }
}

#[cfg(test)]
mod tests {
    use super::PriceSchedule;

    #[test]
    fn parses_successive_prices_in_sun() {
        let schedule = PriceSchedule::parse("0:1,100:2").unwrap();
        assert_eq!(schedule.points.len(), 2);
        assert!(PriceSchedule::parse("10:1,9:2").is_err());
        let same = PriceSchedule::parse("10:1,10:2").unwrap();
        assert_eq!(same.points.iter().map(|p| p.price_sun).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(schedule.points[0].timestamp_ms, 0);
        assert_eq!(schedule.points[0].price_sun, 1);
        assert_eq!(schedule.points[1].timestamp_ms, 100);
        assert_eq!(schedule.points[1].price_sun, 2);
        assert!(PriceSchedule::parse("").is_err());
        assert!(PriceSchedule::parse("0").is_err());
        assert!(PriceSchedule::parse("-1:1").is_err());
    }
}
