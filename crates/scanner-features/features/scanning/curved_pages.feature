Feature: Curved book page correction
  A page photographed in an open book bends up from the spine, so its
  lines curve in the photo and the text near the spine is squeezed. When
  the user asks for it, the scanner flattens the page: the lines become
  straight and the columns get their true spacing back.

  Scenario: The user turns on curved page correction
    Given a photo of a curved book page printed with a grid
    And the user marks the page corners
    And the user turns curved page correction on
    When the scanner scans the photo
    Then the scanner reports that it corrected a curved page
    And the grid lines on the page are straight within 1 pixel
    And the grid columns are within 1.2% of the page width of their true places

  Scenario: Without correction the lines stay curved
    Given a photo of a curved book page printed with a grid
    And the user marks the page corners
    When the scanner scans the photo
    Then the scanner reports that it did not correct a curved page
    And the grid lines on the page bend by more than 3 pixels

  Scenario: Automatic correction finds a curved page
    Given a photo of a curved book page printed with text
    And the user marks the page corners
    And the user sets curved page correction to automatic
    When the scanner scans the photo
    Then the scanner reports that it corrected a curved page

  Scenario: Automatic correction leaves a flat page as it is
    Given a photo of a page that lies in perspective on a dark desk
    And the user sets curved page correction to automatic
    When the scanner scans the photo
    Then the scanner reports that it did not correct a curved page
    And the page is between 1050 and 1200 pixels wide and between 1400 and 1500 pixels high
