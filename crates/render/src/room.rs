//! Room for pixels, straight from the kernel and straight back to it.
//!
//! macOS's malloc keeps large blocks that were freed for the next one that asks. With pictures of 2 to 30 MB that came to
//! 200 MB and more that nobody used, and `malloc_zone_pressure_relief` doesn't get them back.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::{c_int, c_uint, c_void};
use std::ptr::null_mut;

unsafe extern "C" {
    fn mmap(at: *mut c_void, length: usize, protection: c_int, flags: c_int, file: c_int, offset: i64) -> *mut c_void;
    fn munmap(at: *mut c_void, length: usize) -> c_int;
    fn vm_purgable_control(task: c_uint, at: usize, control: c_int, state: *mut c_int) -> c_int;
    static mach_task_self_: c_uint;
}

/// As large as the smallest thumbnails. Below it malloc is quicker and loses nothing.
const LARGE: usize = 256 * 1024;
/// A page of Apple silicon.
const PAGE: usize = 16 * 1024;
/// `mmap` takes these in place of a file: a block the kernel can be lent, by the name of "Memory Tag 240" in vmmap.
const FLAGS: c_int = 0x0002 | (240 << 24);

struct Room;

#[global_allocator]
static ROOM: Room = Room;

fn is_large(layout: Layout) -> bool {
    layout.size() >= LARGE && layout.align() <= PAGE
}

// SAFETY: each block goes back the way it came, as its layout says which that was. Pages of `mmap` are zero.
unsafe impl GlobalAlloc for Room {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if is_large(layout) { pages(layout.size()) } else { unsafe { System.alloc(layout) } }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if is_large(layout) { pages(layout.size()) } else { unsafe { System.alloc_zeroed(layout) } }
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        if is_large(layout) {
            unsafe { munmap(at.cast(), layout.size()) };
        } else {
            unsafe { System.dealloc(at, layout) }
        }
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller promises a valid size.
        let next = unsafe { Layout::from_size_align_unchecked(size, layout.align()) };
        if !is_large(layout) && !is_large(next) {
            return unsafe { System.realloc(at, layout, size) };
        }
        let new = unsafe { self.alloc(next) };
        if !new.is_null() {
            unsafe {
                at.copy_to_nonoverlapping(new, layout.size().min(size));
                self.dealloc(at, layout);
            }
        }
        new
    }
}

fn pages(size: usize) -> *mut u8 {
    const READ_WRITE: c_int = 1 | 2;
    const PRIVATE_ANONYMOUS: c_int = 0x0002 | 0x1000;
    // SAFETY: new pages, wherever the kernel has room.
    let at = unsafe { mmap(null_mut(), size, READ_WRITE, PRIVATE_ANONYMOUS, FLAGS, 0) };
    if at.addr() == usize::MAX { null_mut() } else { at.cast() }
}

/// Lets the kernel take this block when memory runs short. Until then it is still there, but doesn't count as ours. `block`
/// has to be all of a `Vec`'s; nobody may read it before `take_back`. False for one that is too small.
pub fn lend(block: &[u8]) -> bool {
    control(block, VOLATILE).is_some()
}

/// Whether everything is still in it. Otherwise it is all zeros, and asked again this says yes: the block is ours once more.
pub fn take_back(block: &[u8]) -> bool {
    control(block, KEPT).is_some_and(|was| was != EMPTY)
}

const KEPT: c_int = 0;
const VOLATILE: c_int = 1;
const EMPTY: c_int = 2;

/// The state it was in.
fn control(block: &[u8], state: c_int) -> Option<c_int> {
    const SET_STATE: c_int = 0;
    let at = block.as_ptr().addr();
    if block.len() < LARGE || !at.is_multiple_of(PAGE) {
        return None;
    }
    let mut state = state;
    // SAFETY: a block this large on a page of its own is one of `pages`. The kernel refuses any other.
    let result = unsafe { vm_purgable_control(mach_task_self_, at, SET_STATE, &raw mut state) };
    (result == 0).then_some(state & 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_grow_and_shrink_across_the_border() {
        let mut bytes: Vec<u8> = (0..100_000).map(|at| at as u8).collect();
        for size in [LARGE - 1, LARGE, 3 * LARGE + 5, LARGE, 100_000] {
            bytes.resize(size.max(bytes.len()), 7);
            bytes.truncate(size);
            bytes.shrink_to_fit();
            assert!(bytes.len() == size && bytes[..100_000].iter().enumerate().all(|(at, byte)| *byte == at as u8));
        }
        assert!(vec![0_u8; 5 * LARGE].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn a_lent_block_says_whether_it_is_still_there() {
        let block = vec![5_u8; 2 * LARGE];
        assert!(lend(&block));
        // The kernel may have been quicker than this test, but it never lies.
        let is_there = take_back(&block);
        assert_eq!(block.iter().all(|byte| *byte == 5), is_there);
        assert!(control(&block, EMPTY).is_some());
        assert!(!take_back(&block) && block.iter().all(|byte| *byte == 0));
        // It says so only once.
        assert!(take_back(&block));
    }

    #[test]
    fn only_whole_large_blocks_can_be_lent() {
        assert!(!lend(&vec![1_u8; LARGE / 2]));
        assert!(!lend(&vec![1_u8; 2 * LARGE][16..]));
    }
}
