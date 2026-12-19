# How the scanner models compare with public research

19 December 2026. This study covers Adobe Scan for Android 26.12.14 and FastScan.
Start with **page change and capture quality**. The public paper explains how to train
the two networks. The strongest reference for **page flattening** is UVDoc.

I compared public sources with the [APK study](scanner-vision.md). I checked the operator
inputs, tensor dimensions, layer names and convolution settings in the TensorFlow Lite
graphs. A matching architecture does not identify the weights, training set or runtime
settings. Patent documents describe possible designs. They do not prove which design
the app runs. I did not run Adobe Scan or use its predictions.

## Page change and capture quality

Curtis Wigington of Adobe Research describes two networks in
[Handheld Video Document Scanning, sections 3 and 4](https://arxiv.org/html/2411.00576v1).
One detects a transition. The other decides if the new page is ready. This distinction
matters when a hand holds a page open or the camera moves between pages.

### What matches the APK

1. The published page change network uses the brightness channel of each preview frame.
   The APK graph combines two frames as channels and resizes to 64 × 64 × 2. It has
   nine depthwise convolutions and global maximum pooling. This fits the reduced
   [MobileNetV2](https://arxiv.org/abs/1801.04381) design in the paper.
2. The paper uses two recurrent layers with 64 units each. Each layer has a hidden
   state and a cell state. This accounts for the 256 values in the APK. The graph
   uses 64-element state slices. It returns two scores per frame for a page change
   and nine pairs of attribute scores per frame. The two frames share one network pass.
3. The second network checks promising frames. The APK accepts four channels and
   selects three before the first convolution. A 320 × 320 MobileNetV2 produces
   1,280 pooled features. A dense layer returns 26 values. The graph groups these
   into 13 pairs and applies softmax to each pair. The fourth input channel alone
   is no evidence for a depth sensor or a separate page mask.
4. The paper sets separate thresholds for the start and end of a turn, an initial
   quality check and a final check. The [APK study](scanner-vision.md#graph-inventory)
   found 0.8, 0.2, 0.375 and 0.75 in these roles. The two quality checks have scale
   factors. The paper's experimental thresholds are separate from these values.

Section 3.4 lists nine attributes. They cover a hand on content, a hand on the margin,
missing content, a missing margin, blur, glare over content, a lifted page, a spread
and a page with graphics. These are useful training labels. The number agrees with
the small network. The order and the full set of 13 pairs in the larger network
remain unknown. A finger on an empty margin can be acceptable. A finger on a price
can make a receipt unusable.

### How to train an independent version

The authors collected 632 videos from 144 people. They included views of each side
of a book, full spreads and camera movement between pages. The following steps use
the training method in [sections 3.3 to 4.2](https://arxiv.org/html/2411.00576v1).

1. Mark the midpoint of each turn or camera movement to the next page. Mark time
   intervals when a photo would preserve all content. Keep those labels separate.
2. Train the large network first. Use binary cross entropy for each known attribute.
   Ignore missing labels. Review both confident errors and uncertain cases.
3. Run this independent model on the training videos. Train the small network to
   predict its probabilities for image quality and the human labels for page changes.
4. Preserve aspect ratio with padding. Sample 128 frames per training window.
   Vary frame rates from 20 to 40 frames per second. Rotate in 90-degree steps and
   flip the views. Give extra weight to turns and mark four frames on each side of
   the midpoint as positive.
5. Test a delay of five frames for the turn decision. At 30 frames per second the
   delay is about 167 ms. Assess capture quality on the current frame. The delay
   helps distinguish a brief shake from a real turn.

In [table 2](https://arxiv.org/abs/2411.00576), the single-capture system ran the large
network on 3.7% of frames at a filter threshold of 0.6. Its F1 score was 0.94.
The evaluation used 37 PUCIT videos and fitted a decision rule with five-fold
cross-validation. Only one video used a handheld phone. These results do not predict
FastScan performance. I did not find a public release of the 632 training videos.

Adobe's [capture publication, figures 2 to 7](https://patents.google.com/patent/US20260148552A1/en)
also describes how to retain frames during a slow capture. It spreads samples across
the delay to reduce the risk of losing a complete turn. It checks the actual photo
after the shutter fires. The hand or camera can move after the preview check.

### A test that can expose missed pages

FastScan's [live capture code](../../crates/scanner-quality/src/capture.rs) checks
area, confidence, corner movement, time and image quality. Its cooldown cannot
establish that a new page appeared. The [change experiment](../../models/vision/sequence.py)
compares aligned images. Its test with repeated still photos missed one of five changes.
The [SmartDoc test](../specifications/technical-specification.md) produced no captures
in 24,889 frames. The reference pages occupied 5% to 24% of the frame. The default
minimum is 30%. A false capture rate cannot be calculated from this run.

Record continuous clips with pages above and below that limit. Include similar forms
with one changed amount, repeated pages, a paused half-turn, a moving phone, glare and
hands near the text. Keep each person, device, book and desk in one data split.
Run the current detector and both experiments on the same timestamped frames.
Match each photo to at most one valid interval for the correct page. Count missed
pages, extra photos, wrong pages and images with lost content separately. Report
time to first valid photo, the fraction of frames sent to the large model and peak
memory. Repeat with dropped frames. Keep the final test clips out of threshold tuning.

## Page flattening

The [UVDoc paper, section 4](https://arxiv.org/abs/2302.02887) and
[reference implementation](https://github.com/tanguymagne/UVDoc/blob/main/model.py)
give a close match to the APK graph at byte offset 175060. Both use a 712 × 488
image, two 5 × 5 convolutions with stride two, three groups of 3, 4 and 6 residual
blocks and a 45 × 31 grid of coordinate pairs.

I traced the inputs of the APK concatenation back to a common feature map.
The six branches use the same dilation rates as the public implementation.
Dilation sets the spacing between samples in a convolution.

| Branch | Rates in processing order |
| --- | --- |
| 1 | 1 |
| 2 | 2 |
| 3 | 5 |
| 4 | 8, 3, 2 |
| 5 | 12, 7, 4 |
| 6 | 18, 12, 6 |

The APK joins six groups of 128 channels and reduces 768 channels to 128.
Two 5 × 5 convolutions reduce this to 32 channels and then two. The APK uses
depthwise filters and channel weights in the residual blocks. The public model
uses different filters and also predicts a 3D surface during training. Only a
2D result is visible in the APK. The evidence supports a related design.

In UVDoc, each grid point identifies the **source** location for an output pixel.
The coordinates range from −1 to 1. Enlarge the grid with bilinear interpolation.
Sample the original image with that grid. The public model uses an auxiliary 3D
loss during training. FastScan's [experimental model](../../models/vision/README.md)
predicts a displacement from an identity grid. Adding the identity a second time
to UVDoc coordinates would distort the page. The APK coordinate convention still
needs a runtime check.

Use the [public model and training code](https://github.com/tanguymagne/UVDoc) as
a reference on the [UVDoc benchmark](https://github.com/tanguymagne/UVDoc-Dataset).
FastScan already has an [evaluation procedure](real-photo-datasets.md) for 50 photos.
Compare the existing geometry code, the experimental model and UVDoc with identical
crops. Then repeat with automatic crops to isolate boundary errors. Check straight
text lines, OCR errors and inverted grid cells. A grid that folds onto itself can
duplicate text. Fall back to the original crop in that case.

Adobe's [curve and mesh publication](https://patents.google.com/patent/US20240311985A1/en)
describes another method. It fits smooth curves to boundary samples and uses them
to construct a mesh. [Adobe's Android guide](https://www.adobe.com/devnet-docs/adobescan/android/en/scan.html)
confirms correction with incomplete edges. The guide does not identify the algorithm.

## Single pages and open books

### Page boundaries

Adobe's [boundary publication](https://patents.google.com/patent/US20200364875A1/en)
shows the neural network results in figures 5 to 8. The gradient method starts
at figure 9. Merge nearby lines with similar angles and keep up to three lines
per side. This gives up to 81 outlines per set. Compare the colors in bands
inside each outline, outside it and across the boundary.

Figures 21 to 24 show a second check. Start with 16 points. At each end of
each side, subtract one point if the edge continues beyond the corner. Subtract
another if the edge is missing on the inside. In FastScan this could reject a
false corner where a table rule crosses the proposed edge. Test this hypothesis
on the 22 changed crops from the [Rust experiment](../../crates/scanner-eval/examples/scene.rs).
Keep those examples out of the final test.

### A separate outline for each page

Adobe's [book publication](https://patents.google.com/patent/US20240404070A1/en)
describes the edge maps in figures 4 to 8 and the binding in figures 9 to 14.

1. Mark a band around the true edge of each page. For each pixel in the band,
   record the signed horizontal and vertical offsets to the nearest edge point.
2. Train the band classifier with cross entropy. Compute the squared offset
   error only within the true band. This limits the effect of background pixels.
3. In one example, the model produces 384 × 384 maps. Enlarge them to 768 × 768
   and double the offsets to keep distances in output pixels. Add each band's
   pixel value to the vote count at the nearest integer location given by the
   pixel position plus its offsets. Retain locations with enough votes.
4. Combine the two thin edge maps. Fit the outer spread with a Hough transform.
   Compare near-vertical lines with the line through the midpoints of the top
   and bottom edges. One example gives the detected lines 100 initial points
   and the midpoint line 65. Add points for strong gradients on each line.
   Penalize detected lines for tilt and distance from the center. Split the
   spread along the winning line to form the two page outlines.

I checked the final two operators in the [APK book graph](scanner-vision.md#graph-inventory).
A convolution gives 384 × 384 × 8 values. A bilinear resize inside the graph
gives 768 × 768 × 8. This confirms where the enlargement occurs. The publication
describes a mask and two offsets for each page. Two scores for each mask could
explain the eight channels. Neither the channel order nor the scale of the offsets
is confirmed. The [AFM code](https://github.com/cherubicXN/afm_cvpr2019) provides
a separate reference for vectors that point to the nearest line segment.

### Check the fold on real photographs

[Folio Spread Bench](https://huggingface.co/datasets/foliokestrel/folio-spread-bench)
has three points on each binding. These labels support a test of the split line.
They do not give the outside corners of each page. [Folio Fold](https://huggingface.co/foliokestrel/folio-fold)
is a 703 KB ONNX reference. It takes a 160 × 160 grayscale image and predicts
80 horizontal positions plus an outside-book class for each of 40 rows. A line
fit converts the row estimates to two endpoints.

I checked the published predictions against both sets of reference points. I matched
unique image IDs and checked that every image had three marks. At each normalized
height `y`, compute `x = top_x + y * (bottom_x - top_x)`. A cut passes if the largest
horizontal error is at most 2% of the full image width. For the center cut both
endpoints are 0.5. I scored the saved predictions without running the model.

| Photo set | Center cut | Folio Fold | Only center passed | Only model passed |
| --- | ---: | ---: | ---: | ---: |
| Commons and Cleveland | 13/24 | 21/24 | 2 | 10 |
| Metropolitan Museum of Art | 45/48 | 30/48 | 16 | 1 |

Use the [24 reference records](https://huggingface.co/datasets/foliokestrel/folio-spread-bench/blob/main/photographs/reference.jsonl)
with the [24 predictions](https://huggingface.co/foliokestrel/folio-fold/blob/main/evaluation/bench/photos.jsonl).
The [48 reference records and predictions](https://huggingface.co/datasets/foliokestrel/folio-spread-bench/tree/main/met-books)
are in the same directory. The museum photos have mostly centered bindings. Keep the
two results separate. Neither sample estimates the error rate of a handheld scanner.

### Test for text loss

Use new desks and books for the final test. Mark both outlines, the spine and
text near the edges. Compare the existing crop, the endpoint check,
[DocAligner](https://github.com/DocsaidLab/DocAligner) and a model that predicts
edge offsets. Run the same text detector once on each manually corrected page.
Map its text boxes back to the original photo. Count boxes that a proposed crop
cuts or excludes. Check the counts against manual marks because OCR can miss text.
Report page overlap, corner error, missing right pages and fold error separately.
Keep a center cut as a baseline. A correct fold can still divide a table entry.

## Lighting, shadows and repair

- **Torch control.** Adobe's [glare method, figure 8](https://patents.google.com/patent/US10630905B2/en)
  compares the shared document area with the torch off and on. Count pixels whose
  mean RGB intensity crosses a bright threshold when the light turns on. The APK
  passes both images and both corner sets. FastScan's [prototype](../../models/vision/scan.py)
  also checks local contrast. Test glossy sleeves, white margins and small movements.
  Compare lost text in the two exposures before selecting a frame.
- **Shadow correction.** The APK has eight downsampling layers with 4 × 4 kernels,
  eight transposed convolutions and eight concatenations. This resembles the
  [U-Net generator in pix2pix](https://arxiv.org/abs/1611.07004). It does not establish
  the training loss. Adobe describes [protecting printed regions](https://patents.google.com/patent/US10559067B2/en)
  and [using local gradients to preserve faint text](https://patents.google.com/patent/US20250322501A1/en).
  Compare correction against [SD7K](https://cxh-research.github.io/DocShadow-SD7K/),
  which has over 7,000 real image pairs. Check pale ink, colored logos and decimal points.
- **Object removal.** The APK joins RGB and a mask at 1024 × 1024. It has branches
  with 96 and 288 channels at 128 × 128. The 75% split resembles a setting in
  [LaMa](https://github.com/advimman/lama/blob/main/configs/training/big-lama.yaml).
  This is weak evidence. I could not confirm Fourier transforms or the model family.
  Retain the original. Limit generated fills to a separate preview. Ask for another
  photo when an object hides text. A generated fill cannot verify a missing number.

### Glare test on a bright page and a hidden row

I ran a controlled test on the default WebAssembly scanner at commit `9bcc6ab`.
The [quality check](../../crates/scanner-quality/src/metrics.rs) counts gray values
of 250 or more. It reports glare if the count exceeds 5% of the frame.
The [capture logic](../../crates/scanner-quality/src/capture.rs) blocks a photo
if it sees a quality issue. The test used synthetic marks, with no camera or OCR.

To repeat the test, use opaque pixels with equal red, green and blue values.
All coordinates start at the upper left and use pixels. Each size is width × height.

1. Make a 640 × 480 frame at gray level 45. Draw a 420 × 400 page at (110, 40)
   at level 235. Draw 32 × 5 bars at level 30. Start at (150, 120). Use eight
   columns, 42 pixels apart, and 13 rows, 20 pixels apart.
2. Make three separate variants of the control. For the first, change the page
   background to 252. For the second, draw a 340 × 8 strip at level 255 over
   the bars at (145, 119). For the third, put the same strip at (145, 60).
3. Use a new `Scanner(null)` for each case. Call `analyzeFrame` on identical
   copies at 100 ms intervals from 0 to 500 ms. Read the decision at 500 ms.

| Frame | Pixels at or above 250 | Decision |
| --- | ---: | --- |
| Control | 0% | Capture |
| Bright page with all marks visible | 49.27% | Block for glare |
| Strip over the first row | 0.89% | Capture |
| Strip in the margin | 0.89% | Capture |

Detection confidence was 1 in every case. The strips have equal area. No threshold
on their bright pixel count can distinguish them. I also compared the exact page
crops with the control using the experimental `torch_glare` function. It reported
zero affected tiles in all three pairs. This function reduces each page to 96 × 96
before checking contrast in 8 × 8 tiles. It missed the narrow strip.

Test a second check at the original resolution. Align the page, locate dark strokes
in the first exposure and measure how many disappear in newly bright regions.
Skip this comparison if alignment fails. Test whether printed amounts remain legible.
Use [SHDocs](https://github.com/JovinLeong/SHDocs) for aligned reference images
and text annotations. The [SHDocs paper](https://www.proceedings.com/content/079/079017-3072open.pdf)
describes controlled lighting and polarization. Test handheld pairs separately
for exposure changes and camera movement. These checks do not require a generative model.

## Presence, classification and searchable PDF

The presence model has [MobileNetV1](https://arxiv.org/abs/1704.04861) layer names,
13 depthwise stages and a 1,024 to 2 classifier. The document classifier matches
[EfficientNet-B0, table 1](https://proceedings.mlr.press/v97/tan19a/tan19a.pdf).
Its seven stages have widths 16, 24, 40, 80, 112, 192 and 320. They repeat
1, 2, 2, 3, 3, 4 and 1 times. Its final layers map 1,280 features to 128 and
then seven scores. These dimensions do not give the label order.

FastScan uses [PP-OCRv5 mobile models](../../models/manifest.json) for text detection
and Latin text recognition. The Adobe PDF interface exposes word locations and line
baselines. The sources do not identify the complete recognition system in this build.
Use [SmartDoc-QA](https://smartdoc.univ-lr.fr/smartdoc-qa/) to check recognition under
blur and exposure changes. Hold the OCR model fixed. Compare each original, crop and
corrected image. Check that a PDF search selects the visible word after page rotation
and dewarping.

## Order of work

1. Build the video test first. Measure page loss and duplicates before changing capture.
2. Test the public UVDoc model with the existing curved-page evaluator. Keep the original
   crop available. Test flat pages for damage from unnecessary correction.
3. Collect real two-page spreads. Test separate boundary predictions for each side.
4. Test glare and shadow correction against text accuracy. Keep image repair optional.

These are proposed experiments. No external weights or datasets were added.
The [UVDoc source license](https://github.com/tanguymagne/UVDoc/blob/main/LICENSE)
covers the code. Check the terms for each dataset and checkpoint separately before
redistribution.
