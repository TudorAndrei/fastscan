# Camera and image processing study

19 December 2026. The reference was Adobe Scan for Android 26.12.14, build 263884315.
The FastScan baseline was commit `2770ab3`. The two applications did not run side by side.
All numerical comparisons below use FastScan.

See the [comparison with published research](scanner-public-research.md) for the page
change network, capture training, boundary detection, dewarping and image correction.

## What the package establishes

The reference was the base APK and the ARM64 split. The base APK SHA-256 was
`32559e60d675009e62ef0db9184a7dfb6989bd3581b51d4097e939bf48325ba5`.
I used [REA](https://github.com/morluto/rea) 6.4.0 with JADX 0.7.1 for Android methods.
The ELF provider required a different host. I checked the native library with the Android
NDK tools and read TensorFlow Lite graph metadata. I checked constructor defaults against
DEX instructions. Only the observations are in this repository.

This is static evidence. It does not show how often a path runs, phone-specific settings,
server behavior or Adobe's training data. The code and training examples in FastScan are
independent. They use no Adobe weights, code, images or predictions.

### Preview, capture and still photos

1. In `CameraCleanLiveEdgeDetectionAndroidShim`, `GetBoundariesInLivePreview` selects
   heuristic detection. It passes a low-contrast flag and the last document class to
   the next frame. It clears the class hint every sixth frame for business cards and
   every third frame for other classes. For an open book it takes outer points from
   two outlines to show one spread.
2. The constructor for `CameraCleanUtils.BDWorkflow` selects combined detection and
   post-capture processing. The live path overrides both. Native types in
   `libMagicClean.so` identify high and low contrast settings, neural detection and
   fusion. The rule that combines the results is unknown.
3. For an ordinary page, `CameraCleanAndroidShim.GetCorners` divides both dimensions by
   `floor(sqrt(width * height / 147456))`, limited to 1 through 255. A 1920 × 1080 frame
   becomes 640 × 360. The wrapper also prepares a 384 × 384 bitmap. Book detection keeps
   the original size. Portrait books rotate by −90 degrees, then the code maps both sets
   of corners back to the original orientation.
4. `getLiveCornersGray` increments a counter after a detection. The code tests all eight
   corner coordinates separately. A temporary jump can keep the previous stable outline.
   `AdjustCurrentBoundaryConfidence` halves a count above five with integer division.
   It reduces a smaller positive count by one. A slow missed update can clear the count.
5. The constructor sets a 250 ms timer, a 750 ms outline interval, a 1000 ms hint interval
   and a 1500 ms capture enable interval. The thresholds can change. Over 300 ms of
   processing time, `AdjustBoundaryConfidenceThresholds` can lower the display and capture
   counts to 2 and 4. Over 700 ms they can drop to 1 and 3. Book mode sets the high
   time limit to 500 ms. Readiness also requires a condition check and a trigger.
6. `CalculateCropConfidence` considers lost detections, recent corner agreement and
   whether both endpoints of a side coincide with the frame. The caller checks displayed
   outlines first, then all qualifying outlines if the first result is zero. The recovered
   method has incomplete branches. Its exact voting formula remains unknown.

### Light, correction and PDF output

- `AnalyzeLowLight` accumulates consecutive dark observations. `AnalyzeHardShadows`
  supplies an unlit image and its corners to a native shadow check. This can request the
  torch. `AnalyzeGlare` waits more than three timer ticks and supplies both lit and unlit
  images and both corner sets to a native check. A reflection can request torch off.
  The actual comparison is unknown.
- `GetDocClassification` can downsample in two steps. The class names cover books,
  business cards, forms, identity documents, receipts, whiteboards and other documents.
  The channel order is unknown. A separate detector has two outputs and an interface
  that also represents uncertain results.
- `ComputeDocumentCurveForDewarping` requires the original bitmap and selects document
  or book mode. Grid fields and the two-channel output support a coordinate grid
  interpretation. The coordinate convention is unknown. `CropAndClean` validates the
  input and calls native code. Mask fields and a fallback crop flag exist. The exact
  filter sequence and thresholds are unknown.
- The package contains `libPDFLOCRLib.so` and `libScan2PDF.so`. The latter declares
  native PDF creation and text stream functions. Its fields include region rectangles,
  text line baselines, word positions, confidence and page dimensions. This is evidence
  for a positioned text layer. It does not identify the OCR recognizer or where every
  recognition job runs.

### Graph inventory

The seven embedded TensorFlow Lite graphs match model descriptions in the ARM64 library.
The offset is the first byte of the FlatBuffer in that file. Shapes omit the batch axis.
The final two columns describe the observed interface and the independent FastScan approach.

| Task | Offset or asset | Reference input → output | FastScan experiment |
| --- | --- | --- | --- |
| Page boundary | 4535653 | 448 × 448 RGB → 896 × 896 × 4 | Scene segmentation and Rust edge refinement |
| Book boundary | 5638346 | 384 × 384 RGB → 768 × 768 × 8 | Single or left page and right page regions |
| Dewarp | 175060 | 712 × 488 RGB → 45 × 31 × 2 | Residual displacement grid |
| Shadow removal | 6809675 | 256 × 256 RGB → 256 × 256 RGB | Estimate illumination loss and correct full-size pixels |
| Document class | 7743912 | 224 × 224 RGB → 7 scores | Shared classifier with an empty class |
| Document presence | 12449901 | 160 × 160 RGB → 2 scores | One minus the empty probability |
| Object removal | 15715760 | 1024 × 1024 RGB and mask → RGB | Estimate fill inside an explicit mask |
| Capture | capture_6_22_23.tflite | 320 × 320 × 4 → 13 score pairs | Four independent quality flags |
| Page turn | page_turn_2im_002.tflite | Two steps and 256 state values → two prediction arrays and state | Compare pooled features of two aligned views |
| Resizing | resize_to_320.tflite | Dynamic shape with four input channels → padded image | Bilinear resize for network inputs |

The boundary graph has 33 convolutions, 16 depthwise convolutions, ten additions and
seven bilinear resizes. The book graph has 27, 13, eight and six, respectively.
Both end with a bilinear upsample. These are dense maps. The channel meanings are
unknown. Four channels alone do not establish that each channel represents one corner.
The capture graph contains MobileNetV2 layer names. The page-turn graph contains LSTM
gate names and outputs shaped 2 × 2, 2 × 9 × 2 and 256. The score labels remain unknown.

In the second DEX file, the capture wrapper tests the second output value against
0.75 times a threshold multiplier. A separate initial quality check uses 0.375 times
a multiplier. The page-turn wrapper sets a flag at 0.8 and clears it at 0.2. A score of
0.4 can start a weaker path. That path counts observations with a second value of at
least 0.75. It can confirm a turn when the count exceeds ten and the stability value
exceeds 1000. The bytecode does not establish the units of that input. These constants
describe one code path. They do not measure the performance of either model.

## What changed in FastScan

The [still-photo detector](../../crates/scanner-vision/src/refine.rs) runs the existing
Canny and Otsu detector on luminance and color planes. If the best score is below 0.85
or no candidate exists, it can retry with a 320-pixel limit. Integer downsampling must
give a smaller frame. The detector uses the stronger result. If the second pass finds
nothing and the first score is below 0.5, it returns no crop. The editor then keeps the
whole image. The selected scale sets the search radius for the 64 edge samples per side.
The preview keeps one pass. This retry is an original FastScan experiment.

The release evaluator processed 2,555 SmartDoc frames without errors. Mean page-frame
intersection over union (IoU) went from the recorded 0.935 to 0.940. On 270 cluttered
frames it went from 0.648 to 0.675. The fraction at 0.90 or higher went from 88.9% to
89.2%. P95 latency was 22 ms in this run and 16 ms in the previous report. Other builds
and training ran during this test. Use an isolated timing run before drawing speed conclusions.

On ten CORD receipts the mean character error rate fell from 0.161 to 0.076.
Receipt 033 kept the full photo. Receipt 056 got a larger crop. These two examples
account for the improvement. The sample is small and informed the choice of parameters.
See [per-photo results](../../fixtures/real/RESULTS.md). Use `mise run eval` and
`mise run eval-full smartdoc` to repeat the checks.

## Independent models

See [training and inference](../../models/vision/README.md). All runs used seed 712,
batch size 16 and 128 generated validation samples per task. The scene models used the
same validation seed. No physical camera sessions were recorded.

| Measure | Generated training only | With SmartDoc training |
| --- | ---: | ---: |
| Synthetic page mask IoU, pooled pixels | 0.922 | 0.906 |
| Synthetic right book page IoU, pooled pixels | 0.822 | 0.488 |
| Synthetic class accuracy | 92.2% | 85.2% |
| Mean mask IoU on 516 held-out real frames | 0.625 | 0.878 |
| Mean mask IoU on 55 held-out cluttered frames | 0.246 | 0.763 |

The held-out documents share backgrounds with training. The classification and book scores
do not establish real-world performance. For example, the synthetic classifier called receipt
056 a board. Preserve separate checkpoints until a real book and receipt evaluation is available.

The [Rust experiment](../../crates/scanner-eval/examples/scene.rs) ran the mixed model
through rten on uncertain still photos. It fits an outline to the predicted mask. It uses
the closest existing crop if the two have IoU of at least 0.5. Otherwise it refines the
mask outline on the original. These are page-frame scores, separate from pixel mask IoU.

| Held-out sample | Classical | With mask |
| --- | ---: | ---: |
| Mean page-frame IoU, 516 frames | 0.948 | 0.961 |
| Mean page-frame IoU, 55 cluttered frames | 0.694 | 0.823 |
| Frames below 0.50 | 11 | 1 |
| Frames at 0.90 or higher | 466 | 467 |

The mask changed 22 crops. Fourteen improved and eight got worse. On background 5,
datasheet 001 frame 21 fell from 0.872 to 0.338. The extra pass stays experimental.
Test new desks, independent phones, curled receipts and spreads before enabling it.

On synthetic crops, correction reduced mean absolute RGB error outside the mask from
0.137 to 0.017 on a zero-to-one scale. Mean absolute grid error fell from 0.029 for the
identity grid to 0.012. Fill error inside masks was 0.088. These are separate component
tests. They do not measure text fidelity after all operations.

The change classifier passed all 128 generated pairs. On the six SmartDoc reference
pages it classified 11 of 15 different pairs correctly at a 0.5 threshold. It recognized
all six repeats with brightness scaled by 0.8. Real page turns, camera movement, glare,
lighting transitions and duplicate captures still need video tests.

For a sequence check, I repeated the datasheet three times and a second reference page
12 times at 200 ms intervals. The tool reported one turn each for the letter, magazine,
patent and tax page. It missed the paper page. It reported no turn for the repeated
datasheet. The inputs were aligned still images.
