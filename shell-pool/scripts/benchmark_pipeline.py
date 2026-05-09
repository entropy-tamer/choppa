#!/usr/bin/env python3
"""Benchmark shell-pool pipeline vs bash pipeline execution."""

import subprocess
import time
import json
import statistics

def benchmark_shell_pool_pipeline(commands, iterations=10):
    """Benchmark shell-pool pipeline execution."""
    times = []
    for _ in range(iterations):
        start = time.time()
        cmd = ["./target/release/shell-pool", "pipeline"]
        for c in commands:
            cmd.extend(["--command", c])
        result = subprocess.run(cmd, capture_output=True, text=True)
        end = time.time()
        if result.returncode == 0:
            times.append((end - start) * 1000)  # Convert to ms
    return times

def benchmark_bash_pipeline(commands, iterations=10):
    """Benchmark bash pipeline execution."""
    times = []
    for _ in range(iterations):
        start = time.time()
        cmd = " | ".join(commands)
        result = subprocess.run(f"bash -c '{cmd}'", shell=True, capture_output=True, text=True)
        end = time.time()
        if result.returncode == 0:
            times.append((end - start) * 1000)  # Convert to ms
    return times

def main():
    workloads = {
        "2 commands": ["echo hello", "cat"],
        "3 commands": ["echo test", "cat", "cat"],
        "5 commands": ["echo test", "cat", "cat", "cat", "cat"],
    }
    
    iterations = 10
    results = {}
    
    for name, commands in workloads.items():
        print(f"Benchmarking {name}...")
        shell_pool_times = benchmark_shell_pool_pipeline(commands, iterations)
        bash_times = benchmark_bash_pipeline(commands, iterations)
        
        results[name] = {
            "shell_pool": {
                "mean_ms": statistics.mean(shell_pool_times),
                "stdev_ms": statistics.stdev(shell_pool_times) if len(shell_pool_times) > 1 else 0,
                "min_ms": min(shell_pool_times),
                "max_ms": max(shell_pool_times),
            },
            "bash": {
                "mean_ms": statistics.mean(bash_times),
                "stdev_ms": statistics.stdev(bash_times) if len(bash_times) > 1 else 0,
                "min_ms": min(bash_times),
                "max_ms": max(bash_times),
            },
        }
        
        speedup = results[name]["bash"]["mean_ms"] / results[name]["shell_pool"]["mean_ms"]
        results[name]["speedup"] = speedup
        print(f"  Shell-pool: {results[name]['shell_pool']['mean_ms']:.2f}ms (±{results[name]['shell_pool']['stdev_ms']:.2f}ms)")
        print(f"  Bash: {results[name]['bash']['mean_ms']:.2f}ms (±{results[name]['bash']['stdev_ms']:.2f}ms)")
        print(f"  Speedup: {speedup:.2f}x")
    
    with open("assets/pipeline_benchmark_results.json", "w") as f:
        json.dump(results, f, indent=2)
    
    print("\nResults saved to assets/pipeline_benchmark_results.json")

if __name__ == "__main__":
    main()
