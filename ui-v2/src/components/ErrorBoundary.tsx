import React from "react";
import type { Strings } from "../i18n";

interface Props {
  strings: Strings;
  children: React.ReactNode;
}

interface State {
  hasError: boolean;
  errorMessage: string;
}

export class ErrorBoundary extends React.Component<Props, State> {
  state: State = { hasError: false, errorMessage: "" };

  static getDerivedStateFromError(error: Error): State {
    return { hasError: true, errorMessage: error?.message || "Unexpected UI error" };
  }

  componentDidCatch(error: Error) {
    // Keep console diagnostic for developers without crashing the entire shell.
    console.error("Tamra UI error boundary caught:", error);
  }

  private handleReload = () => {
    this.setState({ hasError: false, errorMessage: "" });
  };

  render() {
    if (this.state.hasError) {
      return (
        <div className="error-fallback" role="alert">
          <div className="error-card">
            <h2 style={{ margin: 0 }}>{this.props.strings.errorTitle}</h2>
            <p style={{ margin: 0, color: "var(--ink-secondary)" }}>{this.state.errorMessage}</p>
            <div>
              <button type="button" className="btn btn-primary" onClick={this.handleReload}>
                {this.props.strings.reloadBtn}
              </button>
            </div>
          </div>
        </div>
      );
    }
    return this.props.children;
  }
}
