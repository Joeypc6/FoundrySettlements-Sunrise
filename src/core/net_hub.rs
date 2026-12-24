//! Stand-in for lane d's colony hub; lane d's file replaces this one.
use super::Pos;
use super::camp::Camp;

impl Camp {
    pub fn network_terminal(&self, hut: Pos) -> Option<Pos> {
        self.rt.net.stub_terminals.get(&hut).copied()
    }

    pub fn network_online(&self) -> bool {
        self.rt.net.stub_online
    }
}
