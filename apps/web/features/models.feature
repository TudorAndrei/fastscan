Feature: OCR model integrity
  The app downloads the text recognition models from its own origin and keeps
  a model file only when its size and SHA-256 digest match the model manifest.

  Scenario: A downloaded model with a wrong digest is rejected
    Given the server sends a damaged text detection model
    When the user downloads the text recognition models in Settings
    Then the app shows that the model file is damaged, with a retry action
    And no text recognition model is stored
    And text recognition cannot be turned on
