# Evaluation results

Written by `fastscan-eval run`; specification section 16.3
defines the measures. Latency and peak heap cover `detect_photo` and `scan`
(auto enhancement), native release build.

| Dataset | Samples | Errors | Detected | IoU | Doc IoU | Doc IoU ≥ 0.9 | Corner error (median) | SSIM | SSIM, dewarp auto | Dewarp applied | SSIM, true corners | CER page | WER page | CER photo | WER photo | Latency P50 ms | Latency P95 ms | Peak heap MiB |
| --- | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: |
| cord-v2 | 10 | 0 | 0.400 | — | — | — | — | — | — | — | — | 0.161 | 0.270 | 0.068 | 0.170 | 16 | 22 | 13 |
| smartdoc15-ch1 | 30 | 0 | 1.000 | 0.873 | 0.873 | 0.800 | 0.003 | 0.525 | 0.524 | 0.233 | 0.575 | — | — | — | — | 14 | 17 | 11 |

| Sample | Detected | Doc IoU | Corner error | SSIM | SSIM, dewarp auto | SSIM, true corners | CER page | CER photo | Latency ms | Error |
| --- | --- | --: | --: | --: | --: | --: | --: | --: | --: | --- |
| smartdoc-bg01-datasheet001 | yes | 0.992 | 0.001 | 0.671 | 0.671 | 0.675 | — | — | 17 |  |
| smartdoc-bg02-datasheet001 | yes | 0.981 | 0.002 | 0.689 | 0.612 | 0.684 | — | — | 14 |  |
| smartdoc-bg03-datasheet001 | yes | 0.991 | 0.001 | 0.638 | 0.638 | 0.644 | — | — | 14 |  |
| smartdoc-bg04-datasheet001 | yes | 0.970 | 0.005 | 0.642 | 0.642 | 0.598 | — | — | 14 |  |
| smartdoc-bg05-datasheet001 | yes | 0.885 | 0.026 | 0.500 | 0.503 | 0.524 | — | — | 15 |  |
| smartdoc-bg01-letter001 | yes | 0.984 | 0.002 | 0.768 | 0.768 | 0.733 | — | — | 13 |  |
| smartdoc-bg02-letter001 | yes | 0.992 | 0.001 | 0.762 | 0.762 | 0.737 | — | — | 13 |  |
| smartdoc-bg03-letter001 | yes | 0.987 | 0.001 | 0.706 | 0.706 | 0.696 | — | — | 14 |  |
| smartdoc-bg04-letter001 | yes | 0.980 | 0.003 | 0.729 | 0.729 | 0.716 | — | — | 13 |  |
| smartdoc-bg05-letter001 | yes | 0.851 | 0.052 | 0.529 | 0.529 | 0.607 | — | — | 16 |  |
| smartdoc-bg01-magazine001 | yes | 0.983 | 0.003 | 0.550 | 0.550 | 0.521 | — | — | 14 |  |
| smartdoc-bg02-magazine001 | yes | 0.962 | 0.008 | 0.300 | 0.300 | 0.532 | — | — | 13 |  |
| smartdoc-bg03-magazine001 | yes | 0.981 | 0.002 | 0.520 | 0.520 | 0.441 | — | — | 15 |  |
| smartdoc-bg04-magazine001 | yes | 0.905 | 0.009 | 0.340 | 0.340 | 0.455 | — | — | 13 |  |
| smartdoc-bg05-magazine001 | yes | 0.822 | 0.069 | 0.262 | 0.262 | 0.359 | — | — | 16 |  |
| smartdoc-bg01-paper001 | yes | 0.982 | 0.003 | 0.734 | 0.645 | 0.617 | — | — | 14 |  |
| smartdoc-bg02-paper001 | yes | 0.986 | 0.002 | 0.669 | 0.669 | 0.542 | — | — | 13 |  |
| smartdoc-bg03-paper001 | yes | 0.986 | 0.002 | 0.646 | 0.646 | 0.632 | — | — | 14 |  |
| smartdoc-bg04-paper001 | yes | 0.977 | 0.004 | 0.626 | 0.614 | 0.478 | — | — | 13 |  |
| smartdoc-bg05-paper001 | yes | 0.000 | 0.459 | 0.135 | 0.135 | 0.447 | — | — | 14 |  |
| smartdoc-bg01-patent001 | yes | 0.989 | 0.001 | 0.721 | 0.721 | 0.728 | — | — | 13 |  |
| smartdoc-bg02-patent001 | yes | 0.984 | 0.002 | 0.749 | 0.749 | 0.695 | — | — | 13 |  |
| smartdoc-bg03-patent001 | yes | 0.987 | 0.002 | 0.726 | 0.726 | 0.677 | — | — | 14 |  |
| smartdoc-bg04-patent001 | yes | 0.971 | 0.009 | 0.625 | 0.642 | 0.654 | — | — | 15 |  |
| smartdoc-bg05-patent001 | yes | 0.206 | 0.325 | 0.424 | 0.424 | 0.633 | — | — | 23 |  |
| smartdoc-bg01-tax001 | yes | 0.966 | 0.010 | 0.238 | 0.238 | 0.513 | — | — | 14 |  |
| smartdoc-bg02-tax001 | yes | 0.948 | 0.008 | 0.230 | 0.230 | 0.505 | — | — | 13 |  |
| smartdoc-bg03-tax001 | yes | 0.970 | 0.009 | 0.295 | 0.426 | 0.521 | — | — | 14 |  |
| smartdoc-bg04-tax001 | yes | 0.967 | 0.012 | 0.247 | 0.224 | 0.368 | — | — | 15 |  |
| smartdoc-bg05-tax001 | yes | 0.000 | 0.382 | 0.084 | 0.084 | 0.316 | — | — | 14 |  |
| cord-test-000 | no | — | — | — | — | — | 0.154 | 0.147 | 6 |  |
| cord-test-008 | no | — | — | — | — | — | 0.014 | 0.014 | 18 |  |
| cord-test-016 | yes | — | — | — | — | — | 0.041 | 0.066 | 13 |  |
| cord-test-024 | no | — | — | — | — | — | 0.022 | 0.006 | 10 |  |
| cord-test-033 | yes | — | — | — | — | — | 0.526 | 0.045 | 8 |  |
| cord-test-040 | no | — | — | — | — | — | 0.235 | 0.185 | 16 |  |
| cord-test-048 | no | — | — | — | — | — | 0.000 | 0.000 | 17 |  |
| cord-test-056 | yes | — | — | — | — | — | 0.486 | 0.086 | 18 |  |
| cord-test-064 | yes | — | — | — | — | — | 0.000 | 0.000 | 22 |  |
| cord-test-072 | no | — | — | — | — | — | 0.135 | 0.135 | 18 |  |
