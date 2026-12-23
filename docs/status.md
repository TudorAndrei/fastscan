# Project status

Production hardening (spec phase 4) is in progress. The app detects when the browser deleted
stored data and suggests a backup restore, and reports full storage without partial writes
([DEC-20261219-detect-storage-eviction-and-keep-files-whose-metadata-is-gone](decisions/20261219-detect-storage-eviction-and-keep-files-whose-metadata-is-gone.md)).
The largest accepted photos (64 MP) are tested in every WASM build. The security review is in
[docs/security/review-2026-12.md](security/review-2026-12.md). The tests on physical phones
and with screen readers follow [docs/testing/device-test-plan.md](testing/device-test-plan.md)
and are not done yet. The tests that need no camera and no screen reader passed in the iOS
simulator (iPhone 17, iOS 26.5, Safari 26.5) after two fixes
([results](testing/simulator-results-2026-12-19.md)).

Physical devices are not tested yet: the camera, the memory limit of a phone, the phone CPU speed,
VoiceOver and TalkBack, and Android need a real device. OCR of a full A4 page takes 14 to 16 s in a
browser on an Apple M5 (target: 3 s, spec section 17).

Real photos: `fixtures/real/` holds 30 SmartDoc 2015 frames and 10 CORD receipts with their
expected output (corners, flat pages, text), and `mise run eval-full` downloads the full
SmartDoc and UVDoc sets
([DEC-20261219-real-photo-evaluation-with-public-datasets](decisions/20261219-real-photo-evaluation-with-public-datasets.md)).
Detection uses the luminance and two color planes, because a white page on a pale desk often has
almost the same luminance as the desk, but a different color. The mean page-frame IoU on 2,555
SmartDoc frames is 0.940 (the first baseline was 0.31), and 89.2 % of the frames have an IoU of 0.9
or more. Clutter is the weak part: IoU 0.675 on the desk with other objects. Receipt OCR has a CER of
0.068 on the photo and 0.076 on the scanned page (spec section 16.3).

For uncertain photos, the scanner tries a second detection scale and refines the selected
edges on the original. The [vision study](research/scanner-vision.md) describes the
measurements. The [experimental vision models](../models/vision/README.md) run separately from
the app. They include training, ONNX export and a Rust evaluation on held-out photos.
