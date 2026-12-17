Feature: Enhancement editor
  The user tunes brightness, contrast and sharpening of a page and compares the page before and
  after the change. The page keeps its settings, so it can be processed again the same way.

  Background:
    Given a document with one imported page
    When the user edits page 1
    And the user opens the adjustments

  Scenario: The page is shown before and after the adjustments
    Then the page is shown side by side before and after the adjustments
    And the brightness, contrast and sharpening sliders have labels

  Scenario: A keyboard change to a slider updates the preview
    When the user raises the brightness by 4 steps with the keyboard
    Then the brightness is "+20%"
    And the after image changes
    And the before image stays the same

  Scenario: The page keeps its adjustments
    When the user raises the brightness by 4 steps with the keyboard
    And the user saves the page
    And the user edits page 1
    And the user opens the adjustments
    Then the brightness is "+20%"

  Scenario: The comparison does not animate when the user prefers reduced motion
    When the user prefers reduced motion
    Then the comparison images have no transition
