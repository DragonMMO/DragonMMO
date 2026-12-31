//! The way between client and simulation. In one program that is memory, but it can act like a
//! network, so neither side gets used to more than it will have.

use std::collections::VecDeque;

use protocol::{Order, Snapshot, through_bytes};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(not(feature = "developer"), allow(dead_code))]
pub enum Carry {
    /// Messages arrive at once and as they are.
    #[default]
    Memory,
    /// Every message becomes bytes and is read again.
    Bytes,
    /// Bytes that also need 0.1 s for each way.
    Slow,
}

#[cfg_attr(not(feature = "developer"), allow(dead_code))]
impl Carry {
    pub fn next(self) -> Self {
        match self {
            Self::Memory => Self::Bytes,
            Self::Bytes => Self::Slow,
            Self::Slow => Self::Memory,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Bytes => "bytes",
            Self::Slow => "bytes, 0.1 s late",
        }
    }

    fn ticks(self) -> u64 {
        if self == Self::Slow { 6 } else { 0 }
    }

    fn pass<T: serde::Serialize + serde::de::DeserializeOwned>(self, message: T) -> T {
        if self == Self::Memory { message } else { through_bytes(&message).expect("a message that can be read again") }
    }
}

/// Messages on their way, with the tick when they arrive.
#[derive(Default)]
pub struct Link {
    pub carry: Carry,
    now: u64,
    orders: VecDeque<(u64, Order)>,
    snapshots: VecDeque<(u64, Snapshot)>,
}

impl Link {
    pub fn send(&mut self, order: Order) {
        self.orders.push_back((self.now + self.carry.ticks(), self.carry.pass(order)));
    }

    /// What reaches the simulation in its next tick.
    pub fn orders(&mut self) -> Vec<Order> {
        self.now += 1;
        let count = self.orders.iter().take_while(|(due, _)| *due < self.now).count();
        self.orders.drain(..count).map(|(_, order)| order).collect()
    }

    pub fn publish(&mut self, snapshot: Snapshot) {
        self.snapshots.push_back((self.now + self.carry.ticks(), self.carry.pass(snapshot)));
    }

    /// The next snapshot that reached the client.
    pub fn snapshot(&mut self) -> Option<Snapshot> {
        let due = self.snapshots.front()?.0;
        if due > self.now {
            return None;
        }
        self.snapshots.pop_front().map(|(_, snapshot)| snapshot)
    }
}

#[cfg(test)]
mod tests {
    use dragon_core::PlayerId;
    use protocol::Command;

    use super::*;

    #[test]
    fn everything_arrives_in_order_and_on_time() {
        for (carry, late) in [(Carry::Memory, 0), (Carry::Bytes, 0), (Carry::Slow, 6)] {
            let mut link = Link { carry, ..Default::default() };
            let mut orders = Vec::new();
            let mut ticks = Vec::new();
            for tick in 0..20 {
                link.send(Order { player: PlayerId(1), command: Command::SetHour(tick as f32) });
                orders.extend(link.orders().into_iter().map(|order| (tick, order.command)));
                link.publish(Snapshot { tick, ..Default::default() });
                while let Some(snapshot) = link.snapshot() {
                    ticks.push((tick, snapshot.tick));
                }
            }
            let right: Vec<(u64, u64)> = (late..20).map(|now| (now, now - late)).collect();
            assert_eq!(ticks, right);
            let right: Vec<(u64, Command)> = right.iter().map(|&(now, sent)| (now, Command::SetHour(sent as f32))).collect();
            assert_eq!(orders, right);
        }
    }
}
