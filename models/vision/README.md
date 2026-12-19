# Experimental scanner models

These are independent FastScan models. They run locally. The web app uses the
[two-scale Rust detector](../../crates/scanner-vision/src/refine.rs) for page outlines.
It uses one small classifier for automatic capture. The web editor also supports
an optional [UVDoc model](uvdoc/README.md#export-the-model-for-the-web-app).
The other experimental ONNX models stay outside the app.
See the [vision study](../../docs/research/scanner-vision.md) for measurements and limits.

## Automatic capture

Run `python models/vision/train_capture.py` with NumPy from the requirements file.
The script generates 3,000 training images and 1,200 test images. It writes the
[weights and parity cases](../../crates/scanner-quality/src/page_model.rs) and
`models/vision/output/capture.json`. Check the result with
`cargo test -p scanner-quality`. The app needs no separate model download.

The network has 11 inputs, 8 hidden units with a tanh activation, and one output.
A score of at least 0.8 permits review of the full frame. The classifier cannot
check for missing text outside the photo. The scanner also checks fine print,
motion, blur, glare and exposure. Use the [video replay](bench/README.md) to
test the complete decision.

## Train and test

Run these commands from the repository root with Python 3.12 and uv.
The first three models use only generated images. Each export checks the ONNX graph,
compares its output with PyTorch and writes a JSON file with the seed, training settings,
metrics and SHA-256 digest. The exporter uses ONNX opset 17. Results can vary by CPU.

```sh
uv venv --python 3.12 models/vision/.venv
source models/vision/.venv/bin/activate
uv pip install -r models/vision/requirements.txt
python -m unittest discover -s models/vision
python models/vision/train.py --task scene --steps 1600
python models/vision/train.py --task restore
python models/vision/train.py --task change
```

For the second scene model, fetch SmartDoc v2.0.0 (1.4 GB). The dataset has
[attribution and source details](../../fixtures/real/README.md#smartdoc-2015-challenge-1).
The experiment resizes the images and converts their four corners into binary masks.
The training set has 2,039 frames. The test set has 516 frames of six different documents.
All views of a page with suffix `001` stay in the test set. The same desks occur in both sets.
The training code replaces a quarter of each synthetic batch with real photos.
It omits defect labels for those photos because the dataset has no such labels.

```sh
cargo run --release -p scanner-eval -- fetch smartdoc
setpath=fixtures/datasets/smartdoc15-ch1/fixtures.json
out=models/vision/output
python models/vision/train.py --task scene --smartdoc "$setpath" --steps 1800 --output "$out/mixed"
python models/vision/photos.py "$out/scene.onnx" "$setpath"
python models/vision/photos.py "$out/mixed/scene.onnx" "$setpath"
cargo run --release -p scanner-eval --example scene -- "$out/mixed/scene.onnx" "$setpath" > "$out/crops.csv"
```

## Run on a photo

Select a new output directory for each command. The first command writes page and right-page
masks and scores. The second writes a correction preview of an already rectified page.
Use --models to select another directory, for example `models/vision/output/mixed` for
the second scene model. The output files stay on the device.

```sh
python models/vision/scan.py fixtures/real/cord/test-056.jpg models/vision/output/inspection
python models/vision/scan.py --page --flatten fixtures/real/smartdoc/reference/letter001.png models/vision/output/page
```

- `--previous FILE` compares the image with a previous aligned page.
- `--page --mask FILE` fills the white parts of a mask with the same size as the page.
  This estimates the background. It cannot recover hidden text. Do not use the generated
  preview as a record of the original document.
- `--page --unlit FILE` compares the illuminated page with the same aligned page without
  the torch. It reports the fraction of tiles that lost contrast and became saturated.
- The prototype accepts photos up to 64 MP and limits full-page processing to 8 MP.

## Model contracts

The input name is `image`. Use a batch of one, channels first, 96 × 96 pixels, float32
samples in [0, 1]. [examples.py](examples.py) defines the label order.
[networks.py](networks.py) defines the layers. [train.py](train.py) defines the losses.

| Model | Input channels | Outputs |
| --- | --- | --- |
| scene | RGB | Three region logits per pixel, eight class logits and four defect logits |
| restore | RGB and a binary mask | Light loss, a 12 × 12 grid of displacement pairs and fill RGB |
| change | Previous and current grayscale pages | One logit for a different page |

The scene decoder uses local edges and a 3 × 3 layout estimate. The three regions are
background, single or left page, and right page. Use softmax for the regions and classes.
Presence is one minus the empty class probability. Use sigmoid for each independent
defect and for the change score. These scores have no calibration on real phones.

For restoration, divide the original pixels by one minus the estimated light loss.
Use fill RGB only inside the mask. For flattening, add the interpolated displacement to
the output grid in normalized coordinates from −1 to 1. Sample the source with bilinear
interpolation and aligned corners. The synthetic training data uses horizontal shear
and vertical bending with known inverse mappings. Folds, torn paper and hidden letters
remain outside that model.

The change detector shares one feature extractor between two pages. It measures the
absolute feature difference after local pooling. It expects two aligned views. The optional
[sequence tool](sequence.py) compares each view with the last accepted page. It uses
the mean absolute difference between neighboring frames to reject motion. It requires
three stable observations over at least 400 ms for a strong change or 1000 ms for a
weaker change. These thresholds need calibration on video. Give it aligned crops at
a fixed interval, in time order. Frame zero is the first accepted page.

```sh
python models/vision/sequence.py --interval-ms 200 frames/*.png
```
