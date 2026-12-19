# Evaluation results

Written by `fastscan-eval run`; specification section 16.3
defines the measures. Latency and peak heap cover `detect_photo` and `scan`
(auto enhancement), native release build.

| Dataset | Samples | Errors | Detected | IoU | Doc IoU | Doc IoU ≥ 0.9 | Corner error (median) | SSIM | SSIM, dewarp auto | Dewarp applied | SSIM, true corners | CER page | WER page | CER photo | WER photo | Latency P50 ms | Latency P95 ms | Peak heap MiB |
| --- | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: | --: |
| cord-v2 | 10 | 0 | 0.300 | — | — | — | — | — | — | — | — | 0.076 | 0.206 | 0.068 | 0.170 | 21 | 29 | 13 |
| smartdoc15-ch1 | 30 | 0 | 1.000 | 0.927 | 0.926 | 0.800 | 0.003 | 0.533 | 0.531 | 0.233 | 0.575 | — | — | — | — | 16 | 23 | 5 |

| Sample | Detected | Doc IoU | Corner error | SSIM | SSIM, dewarp auto | SSIM, true corners | CER page | CER photo | Latency ms | Error |
| --- | --- | --: | --: | --: | --: | --: | --: | --: | --: | --- |
| smartdoc-bg01-datasheet001 | yes | 0.992 | 0.001 | 0.671 | 0.671 | 0.675 | — | — | 16 |  |
| smartdoc-bg02-datasheet001 | yes | 0.981 | 0.002 | 0.689 | 0.612 | 0.684 | — | — | 15 |  |
| smartdoc-bg03-datasheet001 | yes | 0.991 | 0.001 | 0.638 | 0.638 | 0.644 | — | — | 17 |  |
| smartdoc-bg04-datasheet001 | yes | 0.970 | 0.005 | 0.642 | 0.642 | 0.598 | — | — | 16 |  |
| smartdoc-bg05-datasheet001 | yes | 0.874 | 0.035 | 0.498 | 0.498 | 0.524 | — | — | 22 |  |
| smartdoc-bg01-letter001 | yes | 0.984 | 0.002 | 0.768 | 0.768 | 0.733 | — | — | 15 |  |
| smartdoc-bg02-letter001 | yes | 0.992 | 0.001 | 0.762 | 0.762 | 0.737 | — | — | 16 |  |
| smartdoc-bg03-letter001 | yes | 0.987 | 0.001 | 0.706 | 0.706 | 0.696 | — | — | 18 |  |
| smartdoc-bg04-letter001 | yes | 0.980 | 0.003 | 0.729 | 0.729 | 0.716 | — | — | 15 |  |
| smartdoc-bg05-letter001 | yes | 0.838 | 0.060 | 0.521 | 0.521 | 0.607 | — | — | 24 |  |
| smartdoc-bg01-magazine001 | yes | 0.983 | 0.003 | 0.550 | 0.550 | 0.521 | — | — | 16 |  |
| smartdoc-bg02-magazine001 | yes | 0.962 | 0.008 | 0.300 | 0.300 | 0.532 | — | — | 14 |  |
| smartdoc-bg03-magazine001 | yes | 0.981 | 0.002 | 0.520 | 0.520 | 0.441 | — | — | 17 |  |
| smartdoc-bg04-magazine001 | yes | 0.905 | 0.009 | 0.340 | 0.340 | 0.455 | — | — | 15 |  |
| smartdoc-bg05-magazine001 | yes | 0.879 | 0.040 | 0.267 | 0.267 | 0.359 | — | — | 23 |  |
| smartdoc-bg01-paper001 | yes | 0.982 | 0.003 | 0.734 | 0.645 | 0.617 | — | — | 16 |  |
| smartdoc-bg02-paper001 | yes | 0.986 | 0.002 | 0.669 | 0.669 | 0.542 | — | — | 14 |  |
| smartdoc-bg03-paper001 | yes | 0.986 | 0.002 | 0.646 | 0.646 | 0.632 | — | — | 16 |  |
| smartdoc-bg04-paper001 | yes | 0.977 | 0.004 | 0.626 | 0.614 | 0.478 | — | — | 15 |  |
| smartdoc-bg05-paper001 | yes | 0.000 | 0.392 | 0.117 | 0.117 | 0.447 | — | — | 21 |  |
| smartdoc-bg01-patent001 | yes | 0.989 | 0.001 | 0.721 | 0.721 | 0.728 | — | — | 14 |  |
| smartdoc-bg02-patent001 | yes | 0.984 | 0.002 | 0.749 | 0.749 | 0.695 | — | — | 14 |  |
| smartdoc-bg03-patent001 | yes | 0.987 | 0.002 | 0.726 | 0.726 | 0.677 | — | — | 16 |  |
| smartdoc-bg04-patent001 | yes | 0.971 | 0.009 | 0.625 | 0.642 | 0.654 | — | — | 16 |  |
| smartdoc-bg05-patent001 | yes | 0.864 | 0.039 | 0.488 | 0.485 | 0.633 | — | — | 23 |  |
| smartdoc-bg01-tax001 | yes | 0.966 | 0.010 | 0.238 | 0.238 | 0.513 | — | — | 16 |  |
| smartdoc-bg02-tax001 | yes | 0.948 | 0.008 | 0.230 | 0.230 | 0.505 | — | — | 14 |  |
| smartdoc-bg03-tax001 | yes | 0.970 | 0.009 | 0.295 | 0.426 | 0.521 | — | — | 15 |  |
| smartdoc-bg04-tax001 | yes | 0.967 | 0.012 | 0.247 | 0.224 | 0.368 | — | — | 16 |  |
| smartdoc-bg05-tax001 | yes | 0.893 | 0.022 | 0.280 | 0.280 | 0.316 | — | — | 23 |  |
| cord-test-000 | no | — | — | — | — | — | 0.154 | 0.147 | 9 |  |
| cord-test-008 | no | — | — | — | — | — | 0.014 | 0.014 | 22 |  |
| cord-test-016 | yes | — | — | — | — | — | 0.041 | 0.066 | 13 |  |
| cord-test-024 | no | — | — | — | — | — | 0.022 | 0.006 | 16 |  |
| cord-test-033 | no | — | — | — | — | — | 0.083 | 0.045 | 17 |  |
| cord-test-040 | no | — | — | — | — | — | 0.235 | 0.185 | 21 |  |
| cord-test-048 | no | — | — | — | — | — | 0.000 | 0.000 | 22 |  |
| cord-test-056 | yes | — | — | — | — | — | 0.071 | 0.086 | 24 |  |
| cord-test-064 | yes | — | — | — | — | — | 0.000 | 0.000 | 29 |  |
| cord-test-072 | no | — | — | — | — | — | 0.135 | 0.135 | 22 |  |
