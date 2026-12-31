use image::{GrayImage, RgbaImage};
use std::sync::LazyLock;

// 红色通道能区分白色文字、青色勾和暗背景。模板不包含会变化的等级和经验。
static LABEL: LazyLock<GrayImage> = LazyLock::new(|| {
    image::load_from_memory(include_bytes!("../../assets/BlackFlowStackLabel.png"))
        .unwrap()
        .into_luma8()
});
static CONFIRM: LazyLock<GrayImage> = LazyLock::new(|| {
    image::load_from_memory(include_bytes!("../../assets/BlackFlowStackConfirm.png"))
        .unwrap()
        .into_luma8()
});

fn matches(frame: &RgbaImage, template: &GrayImage, left: u32, top: u32) -> bool {
    (top - 2..=top + 2).any(|y| {
        (left - 2..=left + 2).any(|x| {
            let error: u32 = template
                .enumerate_pixels()
                .map(|(dx, dy, p)| u32::from(frame[(x + dx, y + dy)][0].abs_diff(p[0])))
                .sum();
            error < 25 * template.width() * template.height()
        })
    })
}

fn stack_popup(frame: &RgbaImage) -> bool {
    frame.width() >= 1280
        && frame.height() >= 720
        && matches(frame, &LABEL, 585, 370)
        && matches(frame, &CONFIRM, 623, 536)
}

// 胜败两种结算首页都有分段白线和右侧双箭头。统计页的箭头在左侧。
fn first_page(frame: &RgbaImage) -> bool {
    if frame.dimensions() != (1280, 720) {
        return false;
    }
    let divider = (249..=253).any(|x| {
        [310, 380, 520, 620].iter().all(|&y| frame[(x, y)][0] > 200) && frame[(x, 352)][0] < 100
    });
    // 两个深色箭头之间的亮度随结局背景变化，只比较局部反差。
    let red = |x: u32| frame[(x, 360)][0];
    divider && red(1239).saturating_sub(red(1227).max(red(1251))) > 25
}

#[derive(Default)]
pub(crate) enum Settlement {
    #[default]
    Waiting,
    Turned,
    Confirmed,
}

impl Settlement {
    pub fn next_click(&mut self, frame: &RgbaImage) -> Option<(i32, i32, &'static str)> {
        if matches!(self, Self::Waiting) && first_page(frame) {
            *self = Self::Turned;
            Some((1230, 360, "结算首页仍在显示，点击右侧箭头"))
        } else if !matches!(self, Self::Confirmed) && stack_popup(frame) {
            *self = Self::Confirmed;
            Some((645, 558, "点击源流堆栈确认"))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn advance_once_only_when_both_the_divider_and_next_arrow_are_visible() {
        let mut frame = RgbaImage::new(1280, 720);
        let mut settlement = Settlement::default();
        frame.put_pixel(1239, 360, Rgba([61, 61, 61, 255]));
        assert!(settlement.next_click(&frame).is_none());
        for y in [310, 380, 520, 620] {
            frame.put_pixel(251, y, Rgba([255; 4]));
        }
        frame.put_pixel(1251, 360, Rgba([60; 4]));
        assert!(settlement.next_click(&frame).is_none());
        frame.put_pixel(1251, 360, Rgba([13; 4]));
        assert!(matches!(
            settlement.next_click(&frame),
            Some((1230, 360, _))
        ));
        assert!(settlement.next_click(&frame).is_none());
    }

    #[test]
    fn only_the_stack_dialog_has_both_the_label_and_the_upper_checkmark() {
        let mut frame = RgbaImage::new(1280, 720);
        let place = |frame: &mut RgbaImage, image: &GrayImage, x: u32, y: u32| {
            for (dx, dy, p) in image.enumerate_pixels() {
                frame.put_pixel(x + dx, y + dy, Rgba([p[0], p[0], p[0], 255]));
            }
        };
        place(&mut frame, &CONFIRM, 618, 628);
        assert!(!stack_popup(&frame));
        place(&mut frame, &LABEL, 586, 369);
        assert!(!stack_popup(&frame));
        place(&mut frame, &CONFIRM, 622, 537);
        assert!(stack_popup(&frame));
        for mut settlement in [Settlement::Waiting, Settlement::Turned] {
            assert!(matches!(settlement.next_click(&frame), Some((645, 558, _))));
            assert!(settlement.next_click(&frame).is_none());
        }
        let mut other = RgbaImage::new(1280, 720);
        place(&mut other, &CONFIRM, 623, 536);
        assert!(!stack_popup(&other));
    }
}
