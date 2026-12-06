//! Minimal WebAssembly entry points for the RTen runtime spike (Slice 5c.2-1c).
//!
//! This is development tooling, not the shipped app. It embeds the converted
//! `paddle-tiny-det.rten` model and exposes a small C-style API so a plain
//! `WebAssembly.instantiate` can drive inference without wasm-bindgen.
//!
//! The input is the same raw RGB8 buffer and BGR/ImageNet preprocessing as
//! `node/paddle_detect.mjs`. The output is the raw float32 probability map.
//!
//! JS usage:
//!
//! ```js
//! const { instance } = await WebAssembly.instantiate(bytes, {});
//! const e = instance.exports;
//! if (e.init() !== 0) throw new Error(`init failed: ${e.last_error()}`);
//! new Uint8Array(e.memory.buffer).set(rgb, e.input_ptr());
//! if (e.run(width, height) !== 0) throw new Error(`run failed: ${e.last_error()}`);
//! const map = new Float32Array(e.memory.buffer, e.output_ptr(), e.output_len());
//! ```

use std::cell::RefCell;

use rten::{Model, Value};

const MODEL_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/paddle-tiny-det.rten"));

/// The largest input the spike accepts: 960x544 RGB, the same 960 px cap as the
/// evaluation.
const MAX_INPUT_BYTES: usize = 960 * 544 * 3;

const MEAN_BGR: [f32; 3] = [0.406, 0.456, 0.485];
const STD_BGR: [f32; 3] = [0.225, 0.224, 0.229];

struct State {
    model: Option<Model>,
    input: Vec<u8>,
    output: Vec<f32>,
    output_width: u32,
    output_height: u32,
    last_error: i32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        model: None,
        input: vec![0u8; MAX_INPUT_BYTES],
        output: Vec::new(),
        output_width: 0,
        output_height: 0,
        last_error: 0,
    });
}

/// Load the embedded model. Returns 0 on success.
#[unsafe(no_mangle)]
pub extern "C" fn init() -> i32 {
    STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        match Model::load_static_slice(MODEL_BYTES) {
            Ok(model) => {
                state.model = Some(model);
                state.last_error = 0;
                0
            }
            Err(_) => {
                state.last_error = 1;
                1
            }
        }
    })
}

/// Pointer to the RGB input buffer. Write at most [`input_capacity`] bytes.
#[unsafe(no_mangle)]
pub extern "C" fn input_ptr() -> *mut u8 {
    STATE.with(|cell| cell.borrow().input.as_ptr().cast_mut())
}

/// Size of the RGB input buffer in bytes.
#[unsafe(no_mangle)]
pub extern "C" fn input_capacity() -> usize {
    MAX_INPUT_BYTES
}

/// Run inference on `width` x `height` RGB pixels in the input buffer.
/// Returns 0 on success.
#[unsafe(no_mangle)]
pub extern "C" fn run(width: u32, height: u32) -> i32 {
    STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        let State {
            model,
            input,
            output,
            output_width,
            output_height,
            last_error,
        } = &mut *state;

        let Some(model) = model.as_ref() else {
            *last_error = 2;
            return 2;
        };
        let bytes = width as usize * height as usize * 3;
        if width == 0 || height == 0 || bytes > input.len() {
            *last_error = 3;
            return 3;
        }
        let tensor = match to_tensor(&input[..bytes], width, height) {
            Ok(tensor) => tensor,
            Err(()) => {
                *last_error = 4;
                return 4;
            }
        };
        let result = match model.run_one(tensor.into(), None) {
            Ok(result) => result,
            Err(_) => {
                *last_error = 5;
                return 5;
            }
        };
        let Some(view) = result.as_tensor_view::<f32>() else {
            *last_error = 6;
            return 6;
        };
        let Some(data) = view.data() else {
            *last_error = 7;
            return 7;
        };
        if data.len() != width as usize * height as usize {
            *last_error = 8;
            return 8;
        }
        output.clear();
        output.extend_from_slice(data);
        *output_width = width;
        *output_height = height;
        *last_error = 0;
        0
    })
}

/// Pointer to the float32 probability map from the last successful run.
#[unsafe(no_mangle)]
pub extern "C" fn output_ptr() -> *const f32 {
    STATE.with(|cell| cell.borrow().output.as_ptr())
}

/// Length of the probability map in `f32` elements.
#[unsafe(no_mangle)]
pub extern "C" fn output_len() -> usize {
    STATE.with(|cell| cell.borrow().output.len())
}

/// Width of the last probability map.
#[unsafe(no_mangle)]
pub extern "C" fn output_width() -> u32 {
    STATE.with(|cell| cell.borrow().output_width)
}

/// Height of the last probability map.
#[unsafe(no_mangle)]
pub extern "C" fn output_height() -> u32 {
    STATE.with(|cell| cell.borrow().output_height)
}

/// The last error code, or 0 after a successful call.
#[unsafe(no_mangle)]
pub extern "C" fn last_error() -> i32 {
    STATE.with(|cell| cell.borrow().last_error)
}

/// Build the `[1, 3, height, width]` NCHW tensor exactly as the Node detector.
fn to_tensor(rgb: &[u8], width: u32, height: u32) -> Result<Value, ()> {
    let plane = width as usize * height as usize;
    let mut data = vec![0.0f32; 3 * plane];
    for y in 0..height as usize {
        for x in 0..width as usize {
            let source = (y * width as usize + x) * 3;
            let target = y * width as usize + x;
            let r = f32::from(rgb[source]) / 255.0;
            let g = f32::from(rgb[source + 1]) / 255.0;
            let b = f32::from(rgb[source + 2]) / 255.0;
            data[target] = (b - MEAN_BGR[0]) / STD_BGR[0];
            data[plane + target] = (g - MEAN_BGR[1]) / STD_BGR[1];
            data[2 * plane + target] = (r - MEAN_BGR[2]) / STD_BGR[2];
        }
    }
    Value::from_shape(&[1, 3, height as usize, width as usize], data).map_err(|_| ())
}
