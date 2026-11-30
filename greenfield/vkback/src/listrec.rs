//! The state one command list's recording owns: what D3D12's `Reset` returns to its defaults.
//!
//! First step toward recording an Execute's lists on several threads (perf-10, design in the learnings
//! `perf-spikes.md` hand-off 10): a recording thread will own one `ListRec` per list, while the caches
//! and the cross-list state stay with the backend. Today it is one field of `VulkanBackend`, reset at
//! every `begin_list`, with the same semantics as the separate fields it replaces.
//!
//! Reference (rule 9): victory-gpu `State::reset` (draw.rs:960, `*self = State::default(); self.pipeline
//! = pipeline`) and D3D12's `ID3D12GraphicsCommandList::Reset`: no heaps, roots, buffers or targets,
//! the default viewports, topology, stencil reference and blend factor, and the list's initial pipeline.

use crate::fx::{FxNew, HashMap};
use crate::pipestate;
use frame::backend::{Stage, TargetRef};

/// The topology a list starts with: D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST (4). victory-gpu's default
/// state has the same.
pub const DEFAULT_TOPOLOGY: u32 = 4;

pub struct ListRec {
    /// The pipeline draws and dispatches use (the list's initial pipeline after a reset).
    pub cur_pipeline: u64,
    pub bound_heaps: Vec<u64>,
    pub root_consts: HashMap<(Stage, u32), Vec<u32>>,
    pub root_tables: HashMap<(Stage, u32), u64>,
    pub root_views: HashMap<(Stage, u32), u64>,
    pub targets: Vec<TargetRef>,
    pub depth_target: Option<TargetRef>,
    pub viewports: Vec<frame::d3d::Viewport>,
    pub scissors: Vec<frame::d3d::Rect>,
    pub topology: u32,
    /// Stencil reference, blend constants, depth bounds, and the dynamic state set on the list's cb.
    pub list_state: pipestate::ListState,
    /// Live: vertex and index buffers as the title set them.
    pub vertex_views: [Option<frame::d3d::VertexView>; 16],
    pub index_view: Option<frame::d3d::IndexView>,
    /// The next dispatch is counted in threads (`DispatchX` flag 0x20): those threads.
    pub counted_threads: Option<[u32; 3]>,
}

impl ListRec {
    pub fn new() -> Self {
        Self {
            cur_pipeline: 0,
            bound_heaps: vec![],
            root_consts: HashMap::new(),
            root_tables: HashMap::new(),
            root_views: HashMap::new(),
            targets: vec![],
            depth_target: None,
            viewports: vec![],
            scissors: vec![],
            topology: DEFAULT_TOPOLOGY,
            list_state: Default::default(),
            vertex_views: [None; 16],
            index_view: None,
            counted_threads: None,
        }
    }

    /// Back to the state a list starts with, keeping the allocations (~200 lists a present).
    pub fn reset(&mut self, pipeline: u64) {
        self.index_view = None;
        self.vertex_views = Default::default();
        self.bound_heaps.clear();
        self.root_consts.clear();
        self.root_tables.clear();
        self.root_views.clear();
        self.targets.clear();
        self.depth_target = None;
        self.viewports.clear();
        self.scissors.clear();
        self.topology = DEFAULT_TOPOLOGY;
        self.list_state = Default::default();
        self.counted_threads = None;
        self.cur_pipeline = pipeline;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reset list holds what a new one does, apart from its initial pipeline: nothing of the
    /// previous list leaks (an indexed draw before the list's own IASetIndexBuffer once used the
    /// previous list's buffer).
    #[test]
    fn reset_is_a_fresh_list() {
        let mut r = ListRec::new();
        r.cur_pipeline = 7;
        r.bound_heaps.push(1);
        r.root_consts.insert((Stage::Graphics, 0), vec![1, 2]);
        r.root_tables.insert((Stage::Compute, 1), 3);
        r.root_views.insert((Stage::Graphics, 2), 4);
        let t = TargetRef { handle: 1, resource: 5, desc: None, depth: false };
        r.targets.push(t);
        r.depth_target = Some(TargetRef { depth: true, ..t });
        r.viewports.push(frame::d3d::Viewport { x: 0.0, y: 0.0, w: 8.0, h: 8.0, min_depth: 0.0, max_depth: 1.0 });
        r.scissors.push(frame::d3d::Rect { left: 0, top: 0, right: 8, bottom: 8 });
        r.topology = 17;
        r.vertex_views[3] = Some(frame::d3d::VertexView { address: 0x1000, size: 64, stride: 16 });
        r.index_view = Some(frame::d3d::IndexView { address: 0x2000, size: 64, format: 57 });
        r.counted_threads = Some([1, 2, 3]);
        r.reset(9);
        let f = ListRec::new();
        assert_eq!(r.cur_pipeline, 9);
        assert!(r.bound_heaps.is_empty() && r.root_consts.is_empty() && r.root_tables.is_empty() && r.root_views.is_empty());
        assert!(r.targets.is_empty() && r.depth_target.is_none() && r.viewports.is_empty() && r.scissors.is_empty());
        assert_eq!(r.topology, f.topology);
        assert!(r.vertex_views.iter().all(Option::is_none) && r.index_view.is_none() && r.counted_threads.is_none());
        assert_eq!(format!("{:?}", r.list_state), format!("{:?}", f.list_state));
    }
}
