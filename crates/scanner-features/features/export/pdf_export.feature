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
