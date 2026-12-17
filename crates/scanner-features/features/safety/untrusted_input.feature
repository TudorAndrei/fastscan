Feature: Safe handling of untrusted input
  Photos and settings come from outside the engine. Bad input gives a clear
  error and never a crash or an unbounded allocation.

  Scenario: A photo larger than the limit is refused
    Given the scanner accepts images of at most 1000 pixels per side
    And a photo of a page that lies in perspective on a dark desk
    When the scanner scans the photo
    Then the scanner refuses it because the image is too large

  Scenario: A photo file larger than the limit is refused before decoding
    Given the scanner accepts images of at most 1000 pixels per side
    And a PNG file of a page that lies in perspective on a dark desk
    When the scanner opens the file
    Then the scanner refuses it because the image is too large

  Scenario: A file that is not an image is refused
    Given a file that contains only text
    When the scanner opens the file
    Then the scanner refuses it because the format is not supported

  Scenario: A cut-off image file is refused
    Given a PNG file of a page that lies in perspective on a dark desk
    And the file is cut off after half of its bytes
    When the scanner opens the file
    Then the scanner refuses it because the file cannot be read

  Scenario: Corners outside the photo are refused
    Given a photo of an empty surface
    And the user marks corners outside the photo
    When the scanner scans the photo
    Then the scanner refuses it because the corners are not a valid page

  Scenario: Settings with a zero limit are refused
    Given settings that allow images of 0 pixels per side
    When the scanner starts
    Then the scanner refuses it because a resource limit is not valid
