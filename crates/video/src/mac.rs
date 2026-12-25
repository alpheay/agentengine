//! With the system's own encoder, which is a part of the processor.
#![allow(unsafe_code)]
use objc2::AnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_av_foundation as av;
use objc2_core_media::{CMTime, CMTimeFlags};
use objc2_core_video as cv;
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
use std::path::Path;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, String>;

/// The encoder answers within milliseconds. One that does not has stopped.
const PATIENCE: Duration = Duration::from_secs(20);

pub struct Writer {
    writer: Retained<av::AVAssetWriter>,
    input: Retained<av::AVAssetWriterInput>,
    buffers: Retained<av::AVAssetWriterInputPixelBufferAdaptor>,
    size: [u32; 2],
    rate: u32,
    frames: i64,
}

fn dictionary(pairs: &[(&NSString, &AnyObject)]) -> Retained<NSDictionary<NSString, AnyObject>> {
    let (keys, values): (Vec<&NSString>, Vec<&AnyObject>) = pairs.iter().copied().unzip();
    NSDictionary::from_slices(&keys, &values)
}

fn known<T: ?Sized>(name: Option<&'static T>) -> Result<&'static T> {
    name.ok_or_else(|| "this system lacks a part of its encoder".into())
}

impl Writer {
    /// `file` is not there yet.
    pub fn new(file: &Path, size: [u32; 2], rate: u32, bits: u32) -> Result<Self> {
        let number = |v: u32| NSNumber::new_u32(v);
        let url = NSURL::from_file_path(file).ok_or("the name of the file cannot be used")?;
        // SAFETY: the settings have the types that their documentation asks for, and the size is even and not 0.
        unsafe {
            let kind = known(av::AVFileTypeMPEG4)?;
            let writer = av::AVAssetWriter::assetWriterWithURL_fileType_error(&url, kind)
                .map_err(|e| e.localizedDescription().to_string())?;
            writer.setShouldOptimizeForNetworkUse(true);
            let colors = dictionary(&[
                (known(av::AVVideoColorPrimariesKey)?, known(av::AVVideoColorPrimaries_ITU_R_709_2)?),
                (known(av::AVVideoTransferFunctionKey)?, known(av::AVVideoTransferFunction_ITU_R_709_2)?),
                (known(av::AVVideoYCbCrMatrixKey)?, known(av::AVVideoYCbCrMatrix_ITU_R_709_2)?),
            ]);
            let pace = dictionary(&[
                (known(av::AVVideoAverageBitRateKey)?, &number(bits)),
                (known(av::AVVideoExpectedSourceFrameRateKey)?, &number(rate)),
                (known(av::AVVideoMaxKeyFrameIntervalKey)?, &number(rate)),
            ]);
            let settings = dictionary(&[
                (known(av::AVVideoCodecKey)?, known(av::AVVideoCodecTypeH264)?),
                (known(av::AVVideoWidthKey)?, &number(size[0])),
                (known(av::AVVideoHeightKey)?, &number(size[1])),
                (known(av::AVVideoColorPropertiesKey)?, &colors),
                (known(av::AVVideoCompressionPropertiesKey)?, &pace),
            ]);
            let video = known(av::AVMediaTypeVideo)?;
            if !writer.canApplyOutputSettings_forMediaType(Some(&settings), video) {
                return Err(format!("the system makes no video of {}x{}", size[0], size[1]));
            }
            let input = av::AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(video, Some(&settings));
            input.setExpectsMediaDataInRealTime(false);
            let pixels = dictionary(&[
                (cf(cv::kCVPixelBufferPixelFormatTypeKey), &number(cv::kCVPixelFormatType_32BGRA)),
                (cf(cv::kCVPixelBufferWidthKey), &number(size[0])),
                (cf(cv::kCVPixelBufferHeightKey), &number(size[1])),
            ]);
            let buffers =
                av::AVAssetWriterInputPixelBufferAdaptor::initWithAssetWriterInput_sourcePixelBufferAttributes(
                    av::AVAssetWriterInputPixelBufferAdaptor::alloc(),
                    &input,
                    Some(&pixels),
                );
            writer.addInput(&input);
            let new = Self { writer, input, buffers, size, rate, frames: 0 };
            if !new.writer.startWriting() {
                return Err(new.fault());
            }
            new.writer.startSessionAtSourceTime(new.time(0));
            Ok(new)
        }
    }

    fn time(&self, frame: i64) -> CMTime {
        CMTime { value: frame, timescale: self.rate as i32, flags: CMTimeFlags::Valid, epoch: 0 }
    }

    fn fault(&self) -> String {
        // SAFETY: a plain question.
        let error = unsafe { self.writer.error() };
        error.map_or("the encoder of the system has stopped".into(), |e| e.localizedDescription().to_string())
    }

    /// The pixels of one picture, four bytes each.
    pub fn push(&mut self, rgba: &[u8]) -> Result<()> {
        autoreleasepool(|_| {
            let began = Instant::now();
            // SAFETY: a plain question.
            while !unsafe { self.input.isReadyForMoreMediaData() } {
                if began.elapsed() > PATIENCE || unsafe { self.writer.status() } != av::AVAssetWriterStatus::Writing {
                    return Err(self.fault());
                }
                std::thread::sleep(Duration::from_micros(200));
            }
            let mut made = std::ptr::null_mut();
            // SAFETY: the pool belongs to the writer, which has begun. The buffer is ours when it is made.
            let buffer = unsafe {
                let pool = self.buffers.pixelBufferPool().ok_or_else(|| self.fault())?;
                cv::CVPixelBufferPool::create_pixel_buffer(None, &pool, NonNull::from(&mut made));
                let made = NonNull::new(made).ok_or("there is no memory for a picture")?;
                objc2_core_foundation::CFRetained::from_raw(made)
            };
            self.fill(&buffer, rgba)?;
            // SAFETY: the buffer has the size and the format that were promised.
            let taken = unsafe { self.buffers.appendPixelBuffer_withPresentationTime(&buffer, self.time(self.frames)) };
            self.frames += 1;
            if taken { Ok(()) } else { Err(self.fault()) }
        })
    }

    fn fill(&self, buffer: &cv::CVPixelBuffer, rgba: &[u8]) -> Result<()> {
        let long = 4 * self.size[0] as usize;
        let none = cv::CVPixelBufferLockFlags::empty();
        // SAFETY: between lock and unlock the memory is ours, and each row lies within it.
        unsafe {
            if cv::CVPixelBufferLockBaseAddress(buffer, none) != 0 {
                return Err("a picture of the encoder cannot be written".into());
            }
            let (to, stride) = (cv::CVPixelBufferGetBaseAddress(buffer), cv::CVPixelBufferGetBytesPerRow(buffer));
            for (y, row) in rgba.chunks_exact(long).take(self.size[1] as usize).enumerate() {
                let to = std::slice::from_raw_parts_mut(to.cast::<u8>().add(y * stride), long);
                for (to, from) in to.as_chunks_mut::<4>().0.iter_mut().zip(row.as_chunks::<4>().0) {
                    *to = [from[2], from[1], from[0], 255];
                }
            }
            cv::CVPixelBufferUnlockBaseAddress(buffer, none);
        }
        Ok(())
    }

    pub fn finish(self) -> Result<()> {
        // SAFETY: nothing is written after this.
        unsafe {
            self.input.markAsFinished();
            self.writer.endSessionAtSourceTime(self.time(self.frames));
            self.writer.finishWritingWithCompletionHandler(&block2::RcBlock::new(|| ()));
            let began = Instant::now();
            while self.writer.status() == av::AVAssetWriterStatus::Writing && began.elapsed() < PATIENCE {
                std::thread::sleep(Duration::from_millis(1));
            }
            if self.writer.status() == av::AVAssetWriterStatus::Completed { Ok(()) } else { Err(self.fault()) }
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // One that is still at work would write its file after everybody has gone. For a finished one this does nothing.
        // SAFETY: it has begun, as every `Writer` has.
        unsafe { self.writer.cancelWriting() };
    }
}

/// A text of the older kind is one of the newer too.
fn cf(name: &objc2_core_foundation::CFString) -> &NSString {
    // SAFETY: the system promises it for these two types.
    unsafe { &*std::ptr::from_ref(name).cast() }
}
