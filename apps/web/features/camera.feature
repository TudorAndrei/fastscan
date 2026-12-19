Feature: Camera
  The camera shows a live preview, finds the document and takes the photo by
  itself. The scenarios use Chromium's fake camera, which shows a still white
  page on a dark desk.

  Scenario: The camera shows a live preview
    When the user opens the app
    And the user starts a scan
    Then the camera preview plays
    And the scanner tells the user what to do

  Scenario: The camera captures a steady document by itself
    When the user opens the app
    And the user starts a scan
    Then the camera outlines the document
    And the app opens the crop editor with the captured photo

  Scenario: Save both pages of a book from one photo
    When the user opens the app
    And the user starts a scan
    Then the app opens the crop editor with the captured photo
    When the user splits the book and checks both pages
    Then the camera shows two saved pages
