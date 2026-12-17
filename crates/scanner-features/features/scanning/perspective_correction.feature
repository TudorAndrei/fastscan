Feature: Perspective correction
  A scanned page is flat and rectangular, as if the camera looked straight
  down at it.

  Background:
    Given a photo of a page that lies in perspective on a dark desk

  Scenario: A detected page becomes a flat page
    When the scanner scans the photo
    Then the page is between 1050 and 1200 pixels wide and between 1400 and 1500 pixels high
    And the page area away from the text is near white

  Scenario Outline: The user selects a paper shape
    The page in the photo is upright, so the page shape is upright too.

    Given the user selects the <paper> page shape
    When the scanner scans the photo
    Then the page width to height ratio is <width>:<height>

    Examples:
      | paper         | width | height |
      | A4            | 210   | 297    |
      | A3            | 297   | 420    |
      | US Letter     | 2159  | 2794   |
      | US Legal      | 2159  | 3556   |
      | business card | 5398  | 8560   |

  Scenario: The user turns the page
    Given the user selects the A4 page shape
    And the user turns the page 90 degrees clockwise
    When the scanner scans the photo
    Then the page width to height ratio is 297:210

  Scenario: Corners that the user sets replace detection
    Given a photo of an empty surface
    And the user marks the whole photo as the page
    When the scanner scans the photo
    Then the page is 800 pixels wide and 600 pixels high
