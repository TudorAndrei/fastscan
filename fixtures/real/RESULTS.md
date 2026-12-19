# Evaluation results

Written by `fastscan-eval run`; specification section 16.3
defines the measures. Latency and peak heap cover `detect_photo` and `scan`
(auto enhancement), native release build.

| Dataset | Samples | Errors | Detected | IoU | Doc IoU | Doc IoU ≥ 0.9 | Corner error (median) | SSIM | SSIM, dewarp auto | Dewarp applied | SSIM, true corners | CER page | WER page | CER photo | WER photo | Latency P50 ms | Latency P95 ms | Peak heap MiB |
| --- | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: |
| cord-v2 | 10 | 0 | 0.700 | — | — | — | — | — | — | — | — | 0.418 | 0.513 | 0.138 | 0.268 | 14 | 26 | 20 |
| smartdoc15-ch1 | 30 | 0 | 0.867 | 0.373 | 0.366 | 0.233 | 0.335 | 0.511 | 0.493 | 0.167 | 0.575 | — | — | — | — | 23 | 38 | 30 |

| Sample | Detected | Doc IoU | Corner error | SSIM | SSIM, dewarp auto | SSIM, true corners | CER page | CER photo | Latency ms | Error |
| --- | --- | --: | --: | --: | --: | --: | --: | --: | --: | --- |
| smartdoc-bg01-datasheet001 | yes | 0.445 | 0.271 | 0.601 | 0.601 | 0.675 | — | — | 21 |  |
| smartdoc-bg02-datasheet001 | yes | 0.203 | 0.303 | 0.590 | 0.590 | 0.684 | — | — | 20 |  |
| smartdoc-bg03-datasheet001 | yes | 0.098 | 0.318 | 0.631 | 0.631 | 0.644 | — | — | 21 |  |
| smartdoc-bg04-datasheet001 | yes | 0.205 | 0.358 | 0.624 | 0.624 | 0.598 | — | — | 33 |  |
| smartdoc-bg05-datasheet001 | yes | 0.278 | 0.457 | 0.542 | 0.542 | 0.524 | — | — | 26 |  |
| smartdoc-bg01-letter001 | yes | 0.984 | 0.002 | 0.769 | 0.769 | 0.733 | — | — | 13 |  |
| smartdoc-bg02-letter001 | yes | 0.149 | 0.373 | 0.637 | 0.637 | 0.737 | — | — | 22 |  |
| smartdoc-bg03-letter001 | yes | 0.020 | 0.395 | 0.653 | 0.653 | 0.696 | — | — | 20 |  |
| smartdoc-bg04-letter001 | no | 0.124 | 0.413 | 0.648 | 0.648 | 0.716 | — | — | 32 |  |
| smartdoc-bg05-letter001 | yes | 0.175 | 0.353 | 0.520 | 0.520 | 0.607 | — | — | 28 |  |
| smartdoc-bg01-magazine001 | yes | 0.983 | 0.003 | 0.554 | 0.223 | 0.521 | — | — | 14 |  |
| smartdoc-bg02-magazine001 | yes | 0.173 | 0.331 | 0.307 | 0.307 | 0.532 | — | — | 24 |  |
| smartdoc-bg03-magazine001 | yes | 0.981 | 0.002 | 0.521 | 0.310 | 0.441 | — | — | 13 |  |
| smartdoc-bg04-magazine001 | no | 0.135 | 0.400 | 0.324 | 0.324 | 0.455 | — | — | 31 |  |
| smartdoc-bg05-magazine001 | yes | 0.243 | 0.380 | 0.287 | 0.287 | 0.359 | — | — | 38 |  |
| smartdoc-bg01-paper001 | yes | 0.981 | 0.004 | 0.658 | 0.658 | 0.617 | — | — | 14 |  |
| smartdoc-bg02-paper001 | yes | 0.174 | 0.282 | 0.475 | 0.475 | 0.542 | — | — | 21 |  |
| smartdoc-bg03-paper001 | yes | 0.986 | 0.002 | 0.662 | 0.662 | 0.632 | — | — | 13 |  |
| smartdoc-bg04-paper001 | yes | 0.171 | 0.342 | 0.481 | 0.481 | 0.478 | — | — | 39 |  |
| smartdoc-bg05-paper001 | yes | 0.207 | 0.334 | 0.372 | 0.373 | 0.447 | — | — | 37 |  |
| smartdoc-bg01-patent001 | yes | 0.260 | 0.431 | 0.643 | 0.643 | 0.728 | — | — | 28 |  |
| smartdoc-bg02-patent001 | yes | 0.160 | 0.345 | 0.620 | 0.620 | 0.695 | — | — | 23 |  |
| smartdoc-bg03-patent001 | yes | 0.987 | 0.002 | 0.726 | 0.726 | 0.677 | — | — | 13 |  |
| smartdoc-bg04-patent001 | no | 0.170 | 0.335 | 0.628 | 0.628 | 0.654 | — | — | 30 |  |
| smartdoc-bg05-patent001 | yes | 0.194 | 0.318 | 0.469 | 0.469 | 0.633 | — | — | 21 |  |
| smartdoc-bg01-tax001 | yes | 0.957 | 0.016 | 0.259 | 0.232 | 0.513 | — | — | 14 |  |
| smartdoc-bg02-tax001 | yes | 0.063 | 0.358 | 0.330 | 0.330 | 0.505 | — | — | 29 |  |
| smartdoc-bg03-tax001 | yes | 0.103 | 0.350 | 0.323 | 0.323 | 0.521 | — | — | 23 |  |
| smartdoc-bg04-tax001 | no | 0.121 | 0.364 | 0.333 | 0.333 | 0.368 | — | — | 31 |  |
| smartdoc-bg05-tax001 | yes | 0.235 | 0.353 | 0.156 | 0.170 | 0.316 | — | — | 38 |  |
| cord-test-000 | yes | — | — | — | — | — | 0.338 | 0.228 | 5 |  |
| cord-test-008 | yes | — | — | — | — | — | 0.706 | 0.182 | 17 |  |
| cord-test-016 | yes | — | — | — | — | — | 0.056 | 0.071 | 12 |  |
| cord-test-024 | yes | — | — | — | — | — | 0.994 | 0.011 | 9 |  |
| cord-test-033 | yes | — | — | — | — | — | 0.846 | 0.045 | 10 |  |
| cord-test-040 | yes | — | — | — | — | — | 0.926 | 0.235 | 14 |  |
| cord-test-048 | no | — | — | — | — | — | 0.000 | 0.058 | 17 |  |
| cord-test-056 | no | — | — | — | — | — | 0.100 | 0.086 | 26 |  |
| cord-test-064 | yes | — | — | — | — | — | 0.000 | 0.000 | 25 |  |
| cord-test-072 | no | — | — | — | — | — | 0.213 | 0.461 | 17 |  |
