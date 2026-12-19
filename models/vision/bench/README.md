# Camera and book tests

Run `mise run build-wasm` from the repository root. Both tests load the baseline
WebAssembly package. They need no network access after you get the inputs. Keep
the images, labels and videos outside this repository.

## Capture timing

Extract the [PUCIT archive](http://faculty.pucit.edu.pk/nazarkhan/datasets/pucit_page_turns.zip).
The archive used here had SHA-256
`2f8980e4a7a14abb17cc3913151981c7e28e4df29a7200ca41e408672210e25e`.
Check for 37 MP4 files and 37 matching GT files. Use Node, FFmpeg with ffprobe,
and Python 3.12. The scorer uses only the Python standard library.

```sh
clips=/path/to/VIDEOS-SMALL
bench=models/vision/bench
node "$bench/replay.mjs" "$clips"/*.mp4 > /tmp/fastscan-events.jsonl
python "$bench/score.py" "$clips" < /tmp/fastscan-events.jsonl
```

The scanner starts with no history for each clip. FFmpeg applies the recorded
rotation. The runner uses every sixth frame, starting at frame 1. It passes
the actual presentation times in milliseconds. Each capture request can match
one inclusive interval. The first request in the interval counts as one hit.
Later requests in that interval count as duplicates. Precision includes all
requests in the denominator. Recall includes all intervals, including the first
page of each clip. The last interval in each clip extends past the last decoded
frame. The scorer uses the original labels and never adds frames.

## Binding location

Use the test Parquet files from [Folio Spread Bench](https://huggingface.co/datasets/foliokestrel/folio-spread-bench).
Use DuckDB to pass the encoded images and the three reference points to Node.
Run the command once per file. Set `setname` to `photographs` or `met-books`.

```sh
setname=photographs
duckdb :memory: "COPY (SELECT id, width, height, x, y, to_base64(image.bytes) AS pixels
  FROM '/tmp/$setname.parquet') TO '/tmp/$setname.ndjson' (FORMAT JSON)"
node models/vision/bench/books.mjs "/tmp/$setname.ndjson"
```

A split passes when the horizontal error at each reference point is at most 2%
of the image width. The output gives the number of images and four counts.

- `detected` counts photos with a proposed binding.
- `accepted` counts proposals that pass.
- `centered` counts photos where the image center passes.
- `proposed` counts passing splits in the editor. It uses the center only when
  the detector returns no binding.

The labels do not measure the outer edges of the pages or lost text.
See the [results and limits](../../../docs/research/scanner-public-research.md#fastscan-implementation-results).
