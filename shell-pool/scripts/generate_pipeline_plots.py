#!/usr/bin/env python3
"""Generate plots for pipeline benchmark results."""

import json
import matplotlib.pyplot as plt
import numpy as np

def main():
    with open("assets/pipeline_benchmark_results.json", "r") as f:
        results = json.load(f)
    
    workloads = list(results.keys())
    shell_pool_means = [results[w]["shell_pool"]["mean_ms"] for w in workloads]
    bash_means = [results[w]["bash"]["mean_ms"] for w in workloads]
    shell_pool_stdevs = [results[w]["shell_pool"]["stdev_ms"] for w in workloads]
    bash_stdevs = [results[w]["bash"]["stdev_ms"] for w in workloads]
    
    x = np.arange(len(workloads))
    width = 0.35
    
    fig, ax = plt.subplots(figsize=(10, 6))
    bars1 = ax.bar(x - width/2, shell_pool_means, width, yerr=shell_pool_stdevs, label='Shell-Pool', alpha=0.8)
    bars2 = ax.bar(x + width/2, bash_means, width, yerr=bash_stdevs, label='Bash', alpha=0.8)
    
    ax.set_xlabel('Workload')
    ax.set_ylabel('Execution Time (ms)')
    ax.set_title('Shell-Pool Pipeline vs Bash Pipeline Performance')
    ax.set_xticks(x)
    ax.set_xticklabels(workloads)
    ax.legend()
    ax.grid(axis='y', alpha=0.3)
    
    plt.tight_layout()
    plt.savefig('assets/pipeline_vs_bash_comparison.png', dpi=300)
    print("Saved pipeline_vs_bash_comparison.png")
    
    plt.close()
    
    fig, ax = plt.subplots(figsize=(10, 6))
    speedups = [results[w]["speedup"] for w in workloads]
    colors = ['green' if s >= 1.0 else 'red' for s in speedups]
    bars = ax.bar(workloads, speedups, color=colors, alpha=0.8)
    ax.axhline(y=1.0, color='black', linestyle='--', linewidth=1, label='Parity')
    ax.set_xlabel('Workload')
    ax.set_ylabel('Speedup (Bash / Shell-Pool)')
    ax.set_title('Pipeline Speedup Analysis')
    ax.legend()
    ax.grid(axis='y', alpha=0.3)
    
    for bar, speedup in zip(bars, speedups):
        height = bar.get_height()
        ax.text(bar.get_x() + bar.get_width()/2., height,
                f'{speedup:.2f}x',
                ha='center', va='bottom')
    
    plt.tight_layout()
    plt.savefig('assets/pipeline_speedup_analysis.png', dpi=300)
    print("Saved pipeline_speedup_analysis.png")

if __name__ == "__main__":
    main()
