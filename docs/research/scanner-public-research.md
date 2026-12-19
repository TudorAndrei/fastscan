# How the scanner models compare with public research

19 December 2026. This study covers Adobe Scan for Android 26.12.14 and FastScan.
See [FastScan implementation results](#fastscan-implementation-results) for the new
capture, book, glare and UVDoc tests. The earlier tests below describe the
versions available before these changes.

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

1. Mark the midpoint of each turn or camera movement to the next page. Label
   the visible attributes and capture readiness on individual frames. The researchers
   selected examples with predicted probabilities near 0, 0.5 and 1 for review.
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
The evaluation used 37 PUCIT videos. The researchers fitted a linear regression
with nine attributes and a bias using five-fold cross-validation. Some accepted
frames in PUCIT cut off text that the authors wanted to keep. Only one video
used a handheld phone. These results do not predict FastScan performance.
I did not find a public release of the 632 training videos.

Adobe's [capture publication](https://patents.google.com/patent/US20260148552A1/en)
describes three additional checks.

- Figures 2 and 3 cover a delay in frame processing. When the queue fills, drop
  frames selectively to keep the remaining samples spread across the delay.
  This reduces the risk of losing a complete turn.
- Figure 6 describes a weak turn. A series of good frames can confirm it.
  The APK has a path that starts at 0.4. It checks for a score of at least
  0.75, a count above ten and a stability value above 1000. The unit is unknown.
- One example lowers the capture threshold from 0.8 to 0.2 over two seconds
  while the device stays still. Movement resets it. This could explain the
  threshold multiplier in the APK. The graph and wrapper do not establish this
  schedule. The publication also describes a check of the actual photo after
  the shutter fires.

### A test that can expose missed pages

The earlier FastScan capture code checked area, confidence, corner movement,
time and image quality. Its cooldown could not establish that a new page appeared. The [change experiment](../../models/vision/sequence.py)
compares aligned images. Its test with repeated still photos missed one of five changes.
The [SmartDoc test](../specifications/technical-specification.md) produced no captures
in 24,889 frames. The reference pages occupied 5% to 24% of the frame. The default
minimum is 30%. A false capture rate cannot be calculated from this run.

### Replay of 37 public videos

I downloaded the [PUCIT video archive](http://faculty.pucit.edu.pk/nazarkhan/datasets/pucit_page_turns.zip)
from the authors of [Click-Free, Video-Based Document Capture](https://doi.org/10.1109/ICDAR.2017.344).
The archive passed its ZIP integrity checks. I matched 37 clips to 37 label files.
They contain 763 acceptable capture intervals. This count includes the first
page of each clip. It does not mean 763 transitions.

I decoded 116,017 frames with FFmpeg 9.1 and used every sixth frame starting
with the first. I passed the 19,351 selected frames and their presentation
times to the default WebAssembly `Scanner.analyzeFrame` at commit `b186b83`.
I reset the scanner between clips. I kept the original resolution and applied
the video rotation. This tests the scanner logic offline. It excludes the web
interface, camera autofocus, shutter delay and device timing.

**The live scanner requested zero captures.** The following counts assign
each frame to the first failed condition in the capture code.

| Condition | Frames |
| --- | ---: |
| No outline candidate | 13,634 |
| Best confidence below 0.85 | 5,064 |
| Remaining candidate covers less than 30% of the frame | 653 |

No frame reached the quality or stability checks. A change to the cooldown
or glare threshold alone cannot fix these failures. In one inspected frame
of the first clip, both pages extended outside the image. Test partial pages
and spreads explicitly before requiring four visible corners.

I also ran two separate diagnostics on the same frames at 96 × 96 in grayscale.

- The experimental change network used the first view as its reference. It
  signaled 19 changes in seven videos. Seven signals fell in distinct later
  capture intervals. Twelve fell outside all intervals. The network expects
  aligned pages. These were entire frames. A turn can precede a valid capture,
  so this measures timing overlap only.
- The motion test starts ready for the first page. Count pixels that change by
  at least 16 gray levels between samples. If at least 15% change, permit a new
  proposal. Propose a frame after two consecutive intervals with less than 3%
  change. Wait for new motion before the next proposal. This uses no outlines,
  training data or quality checks.

For the motion test I counted one proposal per distinct valid interval as correct.
Of 868 proposals, 523 reached distinct intervals, 18 were duplicates and 327 fell
outside the labels. The test missed 240 intervals. Precision was 60.3%, recall
was 68.5% and F1 was 0.641. On the handheld clip `20150829_093159H`, it reached
all nine intervals but made six duplicate proposals and one outside the labels.
This is a reason to test motion as a trigger for a quality check. Do not save each
proposal automatically.

I used inclusive frame numbers starting at one. In every clip the final label
ended 11 to 15 frames after the last decoded frame. All intervals started before
the clip ended. I kept the supplied indices. As a sensitivity check, multiplying
each proposal index by the last label endpoint divided by the decoded frame count
and rounding to the nearest frame gave 556 distinct hits. The timing mismatch
remains unresolved. These scores cannot establish a ranking against the paper.

### Handheld validation

For FastScan, mark intervals when all content is visible. This is a separate
evaluation choice. Record clips with pages above and below the size limit. Include similar forms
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

### Reproduce the public grid

The [prediction script](https://github.com/tanguymagne/UVDoc/blob/main/uvdocBenchmark_pred.py)
converts the input to RGB floats and divides by 255. Resize to 488 pixels wide
and 712 high with bilinear interpolation. This changes the aspect ratio.
Each output point gives the **source** location for an output pixel. The first
channel gives x and the second gives y. The nominal image range is −1 to 1.
The last convolution can produce points outside that range.

The [sampling code](https://github.com/tanguymagne/UVDoc/blob/main/utils.py)
enlarges the 45 × 31 grid and samples the original image with bilinear interpolation.
Both steps use `align_corners=True`. The sampler uses zero padding outside the image.
FastScan's [experimental model](../../models/vision/README.md) predicts a displacement
from an identity grid. Adding the identity to UVDoc coordinates would distort
the page. The APK coordinate convention still needs a runtime check.

### Separate image quality from geometry

Section 5.1 of the [paper](https://arxiv.org/abs/2302.02887) describes 50 composite
images. The authors combined photographs of deformed blank sheets with document
textures and backgrounds. The [FastScan evaluator](../../crates/scanner-eval/src/datasets.rs)
uses the shaded image in `img/` and the flat reference in `texture_sample/`.
Its single-scale SSIM includes errors from lighting, cropping and deformation.

For the [upstream evaluation](https://github.com/tanguymagne/UVDoc/blob/main/uvdocBenchmark_eval.py),
predict the grid from `img/`. Apply the same grid to the matching unshaded
`warped_textures/` image. Compare with `texture_sample/`. This is the default
`uwp_texture` mode. The [MATLAB calculation](https://github.com/tanguymagne/UVDoc/blob/main/eval/eval_code/evalUnwarp.m)
adds five weighted SSIM scores at different scales. The authors' [correction](https://github.com/tanguymagne/UVDoc#exclamation-erratum)
reports MS-SSIM 0.785 and aligned distortion 0.119 on all 50 images. The original
scores covered only half the set. Do not rank FastScan against those numbers
with the current metric.

Compare all methods on identical crops first. Apply each crop to both the shaded
input and its unshaded copy. Fit the transform only on the shaded input.
Then repeat with automatic crops. Check line curvature, OCR errors and inverted
grid cells. A grid that folds onto itself can duplicate text. Keep the original
crop available.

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
That version counted gray values of 250 or more. It reported glare if the count
exceeded 5% of the frame.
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

## FastScan implementation results

### Automatic capture

The [capture implementation](../../crates/scanner-quality/src/capture.rs) keeps
a reliable outline when one is available. If the outline is missing or weak,
it checks for a page in the whole frame. The editor keeps the entire photo for
review when this check succeeds. A user must still check for missing text.

The [training script](../../models/vision/train_capture.py) generated 3,000
training images and 1,200 separate test images. Its 11 features describe
brightness, contrast and the distribution of edges on a small gray image.
Eight hidden units and a sigmoid output give a score. At 0.8 the classifier
reached 95.5% accuracy on the synthetic test. It accepted 97.7% of partial
pages and 2.9% of busy backgrounds. These rates apply only to generated images.

The 128-pixel thumbnail can lose small print. The [fine print check](../../crates/scanner-quality/src/print.rs)
examines a gray image up to 640 pixels wide or high. It counts dark strokes
with lighter neighbors two pixels away. Strokes must occur in both directions
and in at least 4 of 16 tiles. The dark stroke count must be at least 1.5 times
the count of bright ridges. Motion and quality checks still apply.

I used the [same 37 PUCIT clips and label intervals](#replay-of-37-public-videos)
for the comparisons below. All runs used the same frame numbers and timestamps.
The [replay and scoring tools](../../models/vision/bench/README.md) count at most
one hit per interval. They count later requests in that interval as duplicates.

| Capture method | Requests | Matched intervals | Missed | Duplicates | Outside labels |
| --- | ---: | ---: | ---: | ---: | ---: |
| Earlier outline requirement | 0 | 0 | 763 | 0 | 0 |
| Outline or classifier with motion checks | 68 | 62 | 701 | 0 | 6 |
| Same checks with fine print detection | 694 | 522 | 241 | 10 | 162 |

The last row is the baseline for the next test. It had 75.2% precision,
68.4% recall and F1 of 0.717.

#### Motion after a page turn

The original 3% limit let some moving pages trigger capture before the valid
interval. The duplicate check could then block the valid capture. A fixed
1% limit reduced early requests but missed two more pages in the only
handheld video. The editor needs to support a handheld camera.

The new [motion check](../../crates/scanner-quality/src/preview.rs) counts changes
of 16 or more gray levels on the thumbnail. Up to 1% of the pixels can change
anywhere. Between 1% and 3%, divide the frame into 16 equal regions. Reject
the frame if one region contains more than a quarter of the changes. This
distinguishes a moving page corner from small changes across the frame.
The 500 ms stability requirement and 15% page change signal stay the same.

| Motion test | Matched out of 763 | Missed | Duplicates | Outside labels | F1 | Handheld out of 9 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 3% limit | 522 | 241 | 10 | 162 | 0.717 | 7 |
| 1% limit | 576 | 187 | 6 | 64 | 0.818 | 5 |
| 1% to 3% with region check | 578 | 185 | 6 | 71 | 0.815 | 7 |

The final WebAssembly replay analyzed 19,351 frames, every sixth frame
from each video. Precision was 88.2% and recall was 75.8%. The region check
retains the original handheld result at a cost of seven extra requests outside
the labels compared with the 1% limit. No run made a duplicate request or a
request outside the labels in the handheld clip.

For motion development, sort filenames and use alternating videos starting
with the first (19 clips). F1 rose from 0.737 to 0.835 in this group and
from 0.686 to 0.786 in the other 18 clips. Earlier work used the motion replay
and frames from the first eight clips to design the page checks. These are
development results. The classifier trained on generated images only.
The video timing mismatch remains. The test measures requests. It does
not measure saved photos or OCR accuracy. A different preview rate can
change the motion between frames.

A gap above 500 ms now restarts the stability timer. All 19,314 intervals
between sampled frames in these clips were below 200 ms. The gap check was
tested separately. After saving a photo, the camera waits for a new view.
Moving away and back can still cause a duplicate. Pages with similar layouts
can still need the manual shutter.

### Book binding

The [book detector](../../crates/scanner-vision/src/book.rs) maps each candidate
spread to a 192 × 128 grid. It searches for a dark valley or bright ridge across
the grid. It requires evidence near both ends. This helps reject a white gap
between two text columns. The proposed pages share the two binding endpoints.
The editor offers a manual center split if there is no reliable line.

| Folio set | Proposed lines | Lines within 2% | Within 2% after center fallback |
| --- | ---: | ---: | ---: |
| Commons and Cleveland | 7 of 24 | 5 of 7 | 15 of 24 |
| Metropolitan Museum of Art | 32 of 48 | 32 of 32 | 47 of 48 |

The [three reference points](#check-the-fold-on-real-photographs) measure binding
location only. The center fallback accounts for 25 of the 62 passing splits.
A full-height rule can look like a binding. The detector uses a straight line
and a common outer outline. It cannot follow a curved binding.

### Glare, shadows and page flattening

I repeated the [four synthetic glare cases](#glare-test-on-a-bright-page-and-a-hidden-row)
through WebAssembly. The scanner accepted the control, bright page and margin
strip. It blocked the strip over the first row. The [glare check](../../crates/scanner-quality/src/metrics.rs)
uses neighboring detail to locate highlights. It cannot tell which characters
a reflection hides. No second exposure is available.

The [illumination filter](../../crates/scanner-enhance/src/illumination.rs)
uses morphological closing on the background grid. It limits smoothing near
a hard shadow edge and limits how much it can whiten a colored area. The
visual regression tests and the OCR error limits for ten CORD receipts passed.
This does not establish an OCR improvement on real shadows.

The [UVDoc evaluation](../../models/vision/uvdoc/README.md) measured MS-SSIM
of 0.785 on the unshaded textures and 0.310 with an identity grid. The public
checkpoint ran on the CPU. Two runs gave identical output images. This benchmark
uses 50 synthetic composites.

The [optional web correction](../decisions/20261219-download-uvdoc-on-first-use-or-from-settings.md)
uses the exported ONNX grid. WebAssembly predicted a grid from each shaded
image and applied it to the corresponding unshaded texture. All 50 grids
passed validation. The maximum absolute coordinate difference from PyTorch
was below 0.000002. Mean MS-SSIM was 0.786. The different byte rounding
rules can affect the last decimal place. These results measure the geometry
of full images. They do not measure text loss after automatic cropping.
The editor downloads the model on first use. Settings also supports a download
for offline use. The geometric correction works without the model.

### Further tests

Use new handheld videos to measure false captures, missed pages and duplicates.
Measure lost text on real book spreads with both outer page outlines marked.
Check glare and shadow correction against text recognition under different
lighting conditions. Check temperature, latency and memory use on phones.
