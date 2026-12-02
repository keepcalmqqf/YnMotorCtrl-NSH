//! Sampling core: incremental decoding, bounded history and UI snapshots.
//!
//! Dependency direction: `serial → protocol → sampling`. This module never
//! touches serial ports, files or UI frameworks.

pub mod aggregator;
pub mod decoder;
pub mod ring;

#[allow(unused_imports)]
pub use aggregator::{
    DEFAULT_CAPACITY, SampleKind, SamplingAggregator, SamplingHandle, Snapshot,
};
#[allow(unused_imports)]
pub use decoder::{
    ADC_TO_CURRENT_NOMINAL, Clock, GroupFormat, PipeDecoder, SamplePoint, UVW_SHUNT_GAIN,
    uvw_adc_to_amps,
};
#[allow(unused_imports)]
pub use ring::RingBuffer;
