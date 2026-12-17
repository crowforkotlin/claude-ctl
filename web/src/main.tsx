import { createRoot } from "react-dom/client";
import { App } from "./App";
import { installGlobalRipple } from "./lib/ripple";
import "./styles/app.css";

installGlobalRipple();

createRoot(document.getElementById("root")!).render(<App />);
