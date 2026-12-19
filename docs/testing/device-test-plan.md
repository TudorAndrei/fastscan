# Device and screen reader test plan

Manual tests of Phase 4 (spec section 17) on physical phones. The automated tests run on a
desktop computer only: Chromium, Firefox and WebKit in Playwright, and WebAssembly in Node.js.
They cannot show the behavior of a phone camera, of the memory limits of a phone, or of a
screen reader. Do these tests before a release that changes the camera, storage, the scanner
engine build or the interface.

## 1. Devices and browsers

Test each row on a physical device. Record the device model, the OS version, the browser
version and the RAM.

| ID  | Platform                 | Browser                     | Minimum (spec 2.3) | Screen reader | Device class                         |
| --- | ------------------------ | --------------------------- | ------------------ | ------------- | ------------------------------------ |
| D1  | iOS 16.4                 | Safari                      | 16.4               | VoiceOver     | Oldest iPhone that runs iOS 16.4     |
| D2  | Current iOS              | Safari, installed to Home   | current            | VoiceOver     | Mid-range iPhone (4–6 GB RAM)        |
| D3  | Android, Chrome 102      | Chrome                      | 102                | TalkBack      | Android phone with 3–4 GB RAM        |
| D4  | Current Android          | Chrome, installed app       | current            | TalkBack      | Mid-range Android phone (6–8 GB RAM) |
| D5  | Current Android          | Firefox                     | 114                | TalkBack      | Any device of D3 or D4               |
| D6  | Current iPadOS           | Safari                      | current            | VoiceOver     | iPad (larger screen, landscape)      |

If a minimum version cannot be installed on a test device, test the lowest version that is
available and record it. A minimum version in spec section 2.3 changes only after a test on
that version.

## 2. Preparation

1. Deploy the build under test (GitHub Pages or `pnpm preview` on the local network over HTTPS;
   the camera needs a secure context).
2. Clear the site data of the app on the device.
3. Print the test pages: an A4 text page, a receipt, a business card and a page of a book.
   Use a dark, plain desk and also a patterned desk.
4. Have a backup file (`.fastscan.zip`) with 3 documents ready on the device.
5. In Settings, note "Scanner build" (Threads, SIMD or Baseline) and "Kept on this device".

## 3. Results

For each test, record: device ID, result (pass, fail, not possible), the time when the spec
gives a target, and notes. A failure gets a GitHub issue with the device ID and the steps.

Recorded results:

- [iOS simulator, 2026-12-19](simulator-results-2026-12-19.md): iPhone 17 simulator, iOS 26.5,
  Safari 26.5. Not a physical device; it has no camera and no phone memory limit.

## 4. Functional tests

| ID  | Test | Steps | Expected result |
| --- | ---- | ----- | --------------- |
| F1  | First start | Open the app URL. | The library shows. In Settings, the scanner build is Threads where the browser supports cross-origin isolation and shared memory, else SIMD. No error message. |
| F2  | Install | Add to Home Screen (iOS) or Install app (Android). Open from the icon. | The app opens full screen with its icon and name. |
| F3  | Offline | After F1, turn on flight mode. Close and open the app. Scan a page. | The library and the scanner work. |
| F4  | Camera permission | Start a scan. Refuse the camera permission, then allow it in the browser settings. | A refusal shows a message that tells what to do. After the permission, the live view shows. |
| F5  | Live detection | Point the camera at the A4 page on the dark desk. | The edges show on the page within 1 s and follow the page. The status says "Hold steady" when the phone is still. |
| F6  | Auto-capture | Hold the phone still over the page. | The app takes the photo without a tap. No capture while the phone moves. |
| F7  | Flash | Turn the flash on and off. | The flash follows the control, where the device has one. On iOS Safari, record whether torch control works. |
| F8  | Crop and filters | Move each corner, turn the page, change the filter. | The preview follows. The saved page has the new corners, rotation and filter. |
| F9  | Multi-page document | Add 10 pages. Reorder two pages. Delete one page. | The order and the count are correct after the app restarts. |
| F10 | PDF export | Export the 10-page document as PDF. Open it in the system viewer. | All pages show in order. |
| F11 | Share | Share a page as JPEG and the PDF to another app. | The other app receives the files. |
| F12 | Photo import | Import 3 photos from the gallery, including one HEIC photo on iOS. | JPEG, PNG and WebP photos import. A format that the engine cannot read shows an error with the file name, and the other photos import. |
| F13 | Share target (Android) | Share 2 photos from the gallery to the installed app. | A new document with 2 pages opens. |
| F14 | OCR | Download the models in Settings. Scan the A4 text page. | The text shows in the page text view. The searchable PDF has selectable text. |
| F15 | Backup | Export a backup. Delete all documents. Import the backup. | The 3 documents and their pages, folders and tags come back. |
| F16 | Sync | Connect WebDAV, Google Drive or Dropbox on two devices. Do the scenarios of `apps/web/features/sync.feature`. | The scenarios pass with the real provider. |
| F17 | Background and return | During a scan, switch to another app for 1 minute, then return. | The camera starts again. No pages are lost. |
| F18 | Orientation | Turn the device to landscape on each screen. | No control is cut off or hidden. |

## 5. Performance and memory

Spec section 12.3 gives the targets for a mid-range device. Use D2 and D4. Measure with a
stopwatch or, better, with the browser's remote developer tools (Safari Web Inspector, Chrome
`chrome://inspect`) and the Performance panel.

| ID  | Test | Steps | Target |
| --- | ---- | ----- | ------ |
| P1  | Live detection rate | Point the camera at the page for 30 s. Record the frame rate in the Performance panel. | 15–30 FPS |
| P2  | Page processing | Capture a page from the main camera (12 MP or the device's full size). Measure from the tap to the crop screen, and from Save to the document screen. | Rectification under 500 ms, enhancement under 750 ms |
| P3  | OCR | Recognize the A4 text page. | Under 3 s |
| P4  | PDF | Export the 10-page document. | Under 3 s |
| P5  | Scanner download | On a clean start, record the transfer size of the scanner `.wasm` file in the Network panel. | Under 2 MB compressed |
| P6  | Large photo | Import the largest photo that the device camera makes (for example 48 MP in full-resolution mode). Save it. | The page saves, or the app shows "The scanner ran out of memory or stopped" and works again after it. The browser does not reload the page. |
| P7  | Many large photos | Import 6 photos of 12 MP or more in one action. | All pages save. The browser does not reload the page. |
| P8  | Long session | Scan 30 pages in one session without a restart. | No slowdown of more than 20% from the first to the last page. The browser does not reload the page. |
| P9  | Threaded memory | On D2 and D4, check that the build is Threads. Repeat P6. | As P6. If the threaded build cannot start, Settings shows SIMD and P6 still passes. |

Record the peak memory of the tab where the developer tools show it (Chrome: Memory panel or
`chrome://memory-internals`; Safari: Timelines, Memory). The vision budget is 150 MB for a
12 MP photo (spec section 12.3); the 64 MP desktop measurement is in spec section 12.2.

## 6. Storage and recovery

| ID  | Test | Steps | Expected result |
| --- | ---- | ----- | --------------- |
| S1  | Storage type | In the remote developer tools, look at the app's storage. | Files are in OPFS where `createWritable` exists, else in the IndexedDB `blobs` store. Record which one each browser uses. |
| S2  | Persistent storage | In Settings, select "Keep data on this device". | Record the result per browser: granted, refused or a prompt. "Kept on this device" shows the new state. |
| S3  | Full storage | Fill the device storage until a few hundred MB are free (for example with a large video). Scan pages until a save fails. | The message says that the storage is full and that nothing was saved. The document has all pages that were saved before. After space is freed, a scan saves. |
| S4  | Eviction on iOS | On D1 or D2, do not open the app for 8 days (Safari deletes the data of sites without user interaction after 7 days, unless the app is on the Home Screen). Then open it in Safari. | If the data is gone, record it. If only a part is gone, the app says that the browser deleted data and suggests a backup restore. |
| S5  | Clear site data | Clear only the files (Chrome: site settings, or delete OPFS in the developer tools). Open the app. | The message "The browser deleted files of N documents" shows. "Open settings" opens Settings with the restore advice. |
| S6  | Interrupted save | Start a save of a page, and close the app at once (swipe it away). Open the app. | The document has the page or does not have it. No broken thumbnail. |

## 7. Accessibility with a screen reader (spec section 14.2)

Do each test with VoiceOver on D1 or D2 and with TalkBack on D3 or D4. Do not look at the
screen for the "Expected result" column where it says so: the screen reader output alone must
be sufficient.

| ID  | Test | Steps | Expected result |
| --- | ---- | ----- | --------------- |
| A1  | Library | Swipe through the library. | Each control has a name that tells what it does ("Scan", "Import photos", "Settings", each document with its title). The order is the visual order. |
| A2  | Camera status | Start a scan with the screen reader on. Hold the phone over the page. | The status changes ("Move closer", "Hold steady", capture) are spoken without a focus move (live region). |
| A3  | Capture without sight | Do A2 without looking at the screen. | The user can capture a page with the spoken status and the capture button alone. |
| A4  | Corner editor | In the crop screen, move the focus to a corner. Move it with the screen reader's adjust gestures (swipe up and down) or a connected keyboard's arrow keys. | Each corner has a name. The position change is spoken or visible in the value. |
| A5  | Filters | Change the filter and the sliders. | Each option has a name and a selected state. Slider values are spoken. |
| A6  | Dialogs | Delete a page. | The focus moves into the dialog. The dialog has a name. After it closes, the focus returns to a sensible control. |
| A7  | Messages | Cause the storage message (S5) and the out-of-memory message (P6). | Each message is spoken once, and its action button is reachable. |
| A8  | Text size | Set the largest system text size (iOS Larger Text, Android font size and display size). | No text is cut off. No control overlaps another. |
| A9  | Contrast and dark mode | Use the app in light and dark mode, and with iOS Increase Contrast. | All text is readable. |
| A10 | Reduced motion | Turn on Reduce Motion (iOS) or Remove animations (Android). | No animation plays that is not needed for the task. |
| A11 | Touch targets | With a finger, use each control on the camera and crop screens. | No wrong control is activated. Each target is at least 44 × 44 CSS px (check with the developer tools if a target seems small). |
| A12 | Keyboard | On D6 with a hardware keyboard, use the full main flow (spec section 14) with Tab, the arrow keys, Enter and Space. | Each control is reachable, and the focus is always visible. |

## 8. After the tests

1. Update spec section 2.3 with the confirmed minimum versions.
2. Update spec section 12.3 and the README with the phone measurements.
3. Update spec section 19.1: lower the severity of a risk only when the tests show it.
4. Close the GitHub issue for Phase 4 when every row has a result and every failure has an issue.
