//! Printing through the platform's print dialog.
use std::io;

use gpui_kit::{App, SharedString, Task, Window};

#[cfg(target_os = "macos")]
#[path = "printing/macos.rs"]
mod native;
#[cfg(target_os = "windows")]
#[path = "printing/windows.rs"]
mod native;

/// A document prepared for the native print dialog. Windows draws the
/// pages of the PDF through Direct2D.
pub trait Printable: Send + 'static {
    fn pdf_bytes(&self) -> io::Result<&[u8]>;
    /// The size of the given page, in points.
    fn page_size(&self, page: usize) -> (f32, f32);
    fn page_count(&self) -> usize;
}

pub struct PrintJob<D> {
    pub title: SharedString,
    pub document: D,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Printed,
    Cancelled,
}

pub type Submission = io::Result<Task<io::Result<Outcome>>>;

#[derive(Debug, PartialEq)]
struct PageSetup {
    width: f32,
    height: f32,
    landscape: bool,
}

impl PageSetup {
    fn from_pdf_size((width, height): (f32, f32)) -> Self {
        Self {
            width: width.min(height),
            height: width.max(height),
            landscape: width > height,
        }
    }
}

/// The pages that exist in the chosen ranges, or all of them without a choice.
#[cfg(any(target_os = "windows", test))]
fn selected_pages(count: u32, ranges: &[(u32, u32)]) -> Vec<usize> {
    let is_chosen = |page: &u32| {
        let mut ranges = ranges.iter();
        ranges.len() == 0 || ranges.any(|&(first, last)| (first..=last).contains(page))
    };
    (1..=count)
        .filter(is_chosen)
        .map(|page| (page - 1) as usize)
        .collect()
}

/// Opens the platform print dialog for `job`, as a sheet on macOS.
pub fn print<D: Printable>(job: PrintJob<D>, window: &mut Window, cx: &App) -> Submission {
    native::print(job, window, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_paper_dimensions_and_preserves_orientation() {
        assert_eq!(
            PageSetup::from_pdf_size((595.2756, 841.8898)),
            PageSetup {
                width: 595.2756,
                height: 841.8898,
                landscape: false
            },
        );
        assert_eq!(
            PageSetup::from_pdf_size((792., 612.)),
            PageSetup {
                width: 612.,
                height: 792.,
                landscape: true
            },
        );
    }

    #[test]
    fn maps_native_page_ranges_to_ordered_pdf_indices() {
        assert_eq!(selected_pages(4, &[(2, 3)]), [1, 2]);
        assert_eq!(selected_pages(5, &[(4, 5), (2, 4)]), [1, 2, 3, 4]);
        assert_eq!(selected_pages(2, &[]), [0, 1]);
        assert_eq!(selected_pages(3, &[(0, 1), (3, 9)]), [0, 2]);
        assert!(selected_pages(3, &[(3, 2), (4, 6)]).is_empty());
    }
}
