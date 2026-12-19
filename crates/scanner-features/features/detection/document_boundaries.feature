Feature: Document boundary detection
  The scanner finds the corners of a document in a photo, so that the user
  does not have to mark them by hand.

  Scenario: The scanner finds the page in a photo
    Given a photo of a page that lies in perspective on a dark desk
    When the scanner looks for documents
    Then it finds the page within 12 pixels of each true corner
    And every candidate has a confidence and an area ratio between 0 and 1

  Scenario: The scanner finds a white page on a pale desk by its color
    Given a photo of a white page on a pale desk of almost the same brightness
    When the scanner looks for documents
    Then it finds the page within 6 pixels of each true corner

  Scenario: The scanner refines the corners of a still photo at full resolution
    Given a 12 megapixel photo of a page that lies in perspective on a dark desk
    When the scanner looks for documents in the still photo
    Then it finds the page within 1.5 pixels of each true corner
    And each corner is closer to the true corner than the corner found on the downscaled frame

  Scenario: The scanner finds no document on an empty surface
    Given a photo of an empty surface
    When the scanner looks for documents
    Then it finds no document

  Scenario: A scan without a document fails clearly
    Given a photo of an empty surface
    When the scanner scans the photo
    Then the scan fails because no document was found
