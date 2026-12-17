Feature: Image enhancement
  The user picks how the scanned page looks. Enhancement never changes the
  photo; each page keeps what is needed to process it again.

  Background:
    Given a photo of a page that lies in perspective on a dark desk

  Scenario Outline: Each enhancement mode gives its color type
    Given the user selects the <mode> enhancement
    When the scanner scans the photo
    Then the page is in <colors>

    Examples:
      | mode            | colors    |
      | original        | color     |
      | auto            | color     |
      | grayscale       | grayscale |
      | black and white | grayscale |

  Scenario: Black and white pages contain only black and white
    Given the user selects the black and white enhancement
    When the scanner scans the photo
    Then every pixel of the page is black or white

  Scenario: A page keeps what is needed to process it again
    Given the user selects the grayscale enhancement
    And the user turns the page 90 degrees clockwise
    When the scanner scans the photo
    Then the page records the corners, the turn, the enhancement and the engine version

  Scenario: Local contrast enhancement makes faint marks stand out
    Given a photo of faint pencil hatching on unevenly lit gray paper
    And the user marks the whole photo as the page
    And the user selects the original enhancement
    And the user turns on local contrast enhancement
    When the scanner scans the photo
    Then the page has at least twice the local contrast of the photo

  Scenario: Local contrast enhancement leaves plain paper unchanged
    Given a photo of an empty surface
    And the user marks the whole photo as the page
    And the user selects the original enhancement
    And the user turns on local contrast enhancement
    When the scanner scans the photo
    Then the page is the same as the photo
