Feature: PDF export
  Scanned pages become one PDF file that any PDF reader opens.

  Background:
    Given a photo of a page that lies in perspective on a dark desk

  Scenario: Several pages become one PDF
    Given the user scanned the photo 3 times
    When the user exports the document as a PDF
    Then the file is a PDF with 3 pages

  Scenario Outline: The user selects a paper size
    Given the user scanned the photo 1 time
    And the user selects <paper> paper
    When the user exports the document as a PDF
    Then every PDF page is <width> by <height> points

    Examples:
      | paper     | width | height |
      | A4        | 595   | 842    |
      | A3        | 842   | 1191   |
      | US Letter | 612   | 792    |
      | US Legal  | 612   | 1008   |

  Scenario: The document title is in the PDF
    Given the user scanned the photo 1 time
    And the user names the document "Lease 2026"
    When the user exports the document as a PDF
    Then the PDF has the title "Lease 2026"

  Scenario: An empty document cannot be exported
    When the user exports the document as a PDF
    Then the export fails because the PDF cannot be made

  Scenario Outline: Recognised text becomes an invisible, searchable layer
    Given the user scanned the photo 2 times
    And OCR recognised the words "<words>" on page 1
    When the user exports the document as a PDF
    Then the text of PDF page 1 is "<words>"
    And PDF page 2 has no text
    And the PDF text is invisible and uses an embedded font

    Examples:
      | language | words                                  |
      | Romanian | În școala țării până mâine Ștefan Țepeș |
      | German   | Größe der Übung für die Straße          |
      | French   | Un été où le garçon a du cœur           |
      | Spanish  | El año del señor y la información       |
      | Italian  | Perché la città è più bella             |
      | English  | The quick brown fox                     |

  Scenario: PDFs are merged in order
    Given a PDF of 2 A4 pages and a PDF of 3 US Letter pages
    When the user merges the PDFs
    Then the merged PDF has 5 pages
    And pages 1 to 2 of the merged PDF are 595 by 842 points
    And pages 3 to 5 of the merged PDF are 612 by 792 points

  Scenario: A damaged file cannot be merged
    Given a PDF of 2 A4 pages and a damaged PDF file
    When the user merges the PDFs
    Then the PDF operation fails because an input PDF is not valid

  Scenario: A PDF is split into page ranges
    Given the user scanned the photo 5 times
    And OCR recognised the page number on every page
    And the user exports the document as a PDF
    When the user splits the PDF into the pages "1-2, 3, 4-5"
    Then the split gives 3 PDFs with 2, 1 and 2 pages
    And split PDF 2 has the text "page-3"
    And split PDF 3 has the text "page-4 page-5"

  Scenario: A page range after the last page is refused
    Given the user scanned the photo 2 times
    And the user exports the document as a PDF
    When the user splits the PDF into the pages "2-3"
    Then the PDF operation fails because the options are not valid

  Scenario: A password protects the PDF with AES-256
    Given the user scanned the photo 1 time
    And the user protects the document with the password "Parolă-ș3cretă"
    When the user exports the document as a PDF
    Then the PDF is encrypted with AES-256
    And the PDF does not open without a password
    And the PDF does not open with the password "wrong"
    And the PDF opens with the password "Parolă-ș3cretă" and has 1 page

  Scenario: PDF/A-2b output has the archival metadata
    Given the user scanned the photo 1 time
    And OCR recognised the words "Arhivă națională" on page 1
    And the user names the document "Arhivă 2026"
    And the user selects PDF/A-2b output
    When the user exports the document as a PDF
    Then the PDF declares PDF/A-2 conformance B in its XMP metadata
    And the XMP metadata has the title "Arhivă 2026"
    And the PDF has an sRGB output intent with an embedded ICC profile
    And the PDF text is invisible and uses an embedded font
    And the PDF has a file identifier and is not encrypted

  Scenario: PDF/A output cannot have a password
    Given the user scanned the photo 1 time
    And the user selects PDF/A-2b output
    And the user protects the document with the password "secret"
    When the user exports the document as a PDF
    Then the PDF operation fails because the options are not valid
