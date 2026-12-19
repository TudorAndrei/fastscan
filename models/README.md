# Web model downloads

## UVDoc

`mise run fetch-models` prepares both UVDoc and OCR for the web app.
`mise run fetch-uvdoc` prepares only [UVDoc](vision/uvdoc/README.md).
The first request to flatten a page downloads the ONNX file. Users can also
download it from **Settings → Page flattening** before they go offline.
The generated download includes the upstream MIT license in
`models/uvdoc-LICENSE.txt`. The CLI model command still handles OCR only.

## OCR models

`manifest.json` lists the OCR model files: role, version, upstream URL, byte size and SHA-256
digest. The files are not in git.

| Role        | File                             | Source                                                         |
| ----------- | -------------------------------- | -------------------------------------------------------------- |
| detection   | `PP-OCRv5_mobile_det.onnx`       | PaddleOCR `PP-OCRv5_mobile_det`, ONNX export by iText (Hugging Face) |
| recognition | `latin_PP-OCRv5_mobile_rec.onnx` | PaddleOCR `latin_PP-OCRv5_mobile_rec`, ONNX export by iText (Hugging Face) |
| dictionary  | `ppocrv5_latin_dict.txt`         | PaddleOCR repository, `ppocr/utils/dict/ppocrv5_latin_dict.txt` |

The URLs name fixed commits, so the bytes cannot change under the same URL. The ONNX files are
exports of the official Paddle inference models (`paddlex/official_inference_model/paddle3.0.0`),
made with the PaddleOCR ONNX guide. The dictionary is the same list as the `character_dict` in
the recognition model's `inference.yml`. rten loads the ONNX files directly; there is no
conversion step.

- The CLI downloads the files on request: `fastscan models download` (to the user cache
  directory, or `--dir`). It checks the size and the digest before it keeps a file.
- The web app downloads them from its own origin (`<base>/models/<file>`) into OPFS, from
  Settings → Data → Models, and checks size and digest with Web Crypto.
  `mise run fetch-models` puts verified copies in `apps/web/public/models/` for the dev server
  and the production build.

When you change a file, change its `version`, `url`, `size` and `sha256` together.

The OCR models and the dictionary are licensed under Apache-2.0; see [NOTICE](NOTICE).
