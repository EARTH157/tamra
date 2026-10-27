"""Export an answer as a PDF or Word file.

Design: docs/superpowers/specs/2026-10-27-export-answer-design.md
"""

LOGO_FILE = "export-logo"  # the header's logo in the data folder; its type is read from its bytes


class ExportUnavailable(Exception):
    """Something export needs is missing on this computer; the message names it."""
