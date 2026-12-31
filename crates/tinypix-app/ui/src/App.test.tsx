import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { App } from "./App";

describe("TinyPix Phase 1 offline desktop shell", () => {
  it("renders four-zone shell and fixed top categories", async () => {
    render(<App />);
    await waitFor(() =>
      expect(screen.getByRole("heading", { name: "视频格式转换" })).toBeInTheDocument(),
    );
    expect(screen.getByRole("tab", { name: "图片工具" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "视频工具" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "工具箱" })).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "设置" })).toBeInTheDocument();
    expect(screen.getByLabelText("任务队列")).toBeInTheDocument();
  });

  it("switches category and toggles light/dark theme", async () => {
    render(<App />);
    fireEvent.click(screen.getByRole("tab", { name: "图片工具" }));
    await waitFor(() => expect(screen.getByRole("heading", { name: "图片缩放" })).toBeInTheDocument());

    const themeBtn = screen.getByRole("button", { name: "切换为深色主题" });
    fireEvent.click(themeBtn);
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(screen.getByRole("button", { name: "切换为浅色主题" })).toBeInTheDocument();
  });

  it("prevents submitting job when output directory is empty", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getByText("开始处理")).toBeInTheDocument());
    fireEvent.click(screen.getByRole("button", { name: "开始处理" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("请先指定输出目录");
  });
});
