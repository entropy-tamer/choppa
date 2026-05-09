#!/usr/bin/env python3
"""Generate performance benchmark plots for shell-pool daemon.

This script reads empirical benchmark results and creates visualizations
comparing daemon vs bash -c execution.
"""

import json
import matplotlib.pyplot as plt
import numpy as np
import seaborn as sns
from pathlib import Path

sns.set_style("whitegrid")

def load_empirical_data():
    """Load empirical benchmark results."""
    results_path = Path(__file__).parent.parent / 'assets' / 'empirical_benchmark_results.json'
    
    if not results_path.exists():
        print(f"Warning: {results_path} does not exist, run benchmarks first")
        return None
    
    with open(results_path) as f:
        return json.load(f)

def create_sequential_comparison_plot(data, output_path):
    """Create comparison plot for sequential execution."""
    if not data or 'sequential' not in data:
        print("No sequential data found")
        return
    
    sequential = data['sequential']
    
    counts = [r['count'] for r in sequential]
    daemon_means = [r['daemon_mean'] * 1000 for r in sequential]  # Convert to ms
    daemon_stds = [r['daemon_std'] * 1000 for r in sequential]
    bash_means = [r['bash_mean'] * 1000 for r in sequential]
    bash_stds = [r['bash_std'] * 1000 for r in sequential]
    speedups = [r['speedup'] for r in sequential]
    
    fig, (ax1, ax2) = plt.subplots(1, 2, figsize=(14, 6))
    fig.suptitle('Shell-Pool Daemon vs Bash -c: Sequential Execution', fontsize=16, fontweight='bold')
    
    # Left plot: Execution time comparison
    x = np.arange(len(counts))
    width = 0.35
    
    bars1 = ax1.bar(x - width/2, daemon_means, width, yerr=daemon_stds, 
                    label='Daemon', color='#1f77b4', alpha=0.8, capsize=5)
    bars2 = ax1.bar(x + width/2, bash_means, width, yerr=bash_stds, 
                    label='Bash -c', color='#ff7f0e', alpha=0.8, capsize=5)
    
    ax1.set_xlabel('Command Count', fontsize=12, fontweight='bold')
    ax1.set_ylabel('Execution Time (ms)', fontsize=12, fontweight='bold')
    ax1.set_title('Execution Time Comparison', fontsize=14, fontweight='bold')
    ax1.set_xticks(x)
    ax1.set_xticklabels(counts)
    ax1.legend(fontsize=11)
    ax1.grid(True, alpha=0.3, axis='y')
    
    # Add value labels on bars
    for bars in [bars1, bars2]:
        for bar in bars:
            height = bar.get_height()
            ax1.annotate(f'{height:.0f}',
                        xy=(bar.get_x() + bar.get_width() / 2, height),
                        xytext=(0, 3), textcoords="offset points",
                        ha='center', va='bottom', fontsize=8)
    
    # Right plot: Speedup
    ax2.bar(counts, speedups, color='#2ca02c', alpha=0.8)
    ax2.set_xlabel('Command Count', fontsize=12, fontweight='bold')
    ax2.set_ylabel('Speedup (x)', fontsize=12, fontweight='bold')
    ax2.set_title('Daemon Speedup Over Bash -c', fontsize=14, fontweight='bold')
    ax2.grid(True, alpha=0.3, axis='y')
    
    # Add average speedup line
    avg_speedup = np.mean(speedups)
    ax2.axhline(y=avg_speedup, color='red', linestyle='--', alpha=0.7, linewidth=2)
    ax2.text(0.02, 0.98, f'Avg: {avg_speedup:.2f}x', 
             transform=ax2.transAxes, fontsize=12, fontweight='bold',
             verticalalignment='top', bbox=dict(boxstyle='round', facecolor='wheat', alpha=0.5))
    
    # Add value labels
    for i, (count, speedup) in enumerate(zip(counts, speedups)):
        ax2.text(i, speedup + 0.05, f'{speedup:.2f}x', 
                ha='center', va='bottom', fontsize=10, fontweight='bold')
    
    plt.tight_layout()
    plt.savefig(output_path, dpi=300, bbox_inches='tight')
    print(f"Generated sequential comparison plot: {output_path}")

def create_performance_scaling_plot(data, output_path):
    """Create plot showing performance scaling with command count."""
    if not data or 'sequential' not in data:
        print("No sequential data found")
        return
    
    sequential = data['sequential']
    
    counts = [r['count'] for r in sequential]
    daemon_means = [r['daemon_mean'] * 1000 for r in sequential]
    bash_means = [r['bash_mean'] * 1000 for r in sequential]
    
    fig, ax = plt.subplots(figsize=(10, 6))
    fig.suptitle('Performance Scaling Analysis', fontsize=16, fontweight='bold')
    
    ax.plot(counts, daemon_means, 'o-', label='Daemon', color='#1f77b4', linewidth=2, markersize=8)
    ax.plot(counts, bash_means, 's-', label='Bash -c', color='#ff7f0e', linewidth=2, markersize=8)
    
    ax.set_xlabel('Command Count', fontsize=12, fontweight='bold')
    ax.set_ylabel('Execution Time (ms)', fontsize=12, fontweight='bold')
    ax.set_title('Linear Scaling Comparison', fontsize=14, fontweight='bold')
    ax.legend(fontsize=11)
    ax.grid(True, alpha=0.3)
    ax.set_yscale('log')
    
    # Add linear fit annotations
    from scipy import stats
    daemon_slope, _, _, _, _ = stats.linregress(counts, daemon_means)
    bash_slope, _, _, _, _ = stats.linregress(counts, bash_means)
    
    ax.text(0.02, 0.98, f'Daemon slope: {daemon_slope:.3f} ms/cmd\nBash slope: {bash_slope:.3f} ms/cmd', 
             transform=ax.transAxes, fontsize=11, fontweight='bold',
             verticalalignment='top', bbox=dict(boxstyle='round', facecolor='lightblue', alpha=0.5))
    
    plt.tight_layout()
    plt.savefig(output_path, dpi=300, bbox_inches='tight')
    print(f"Generated performance scaling plot: {output_path}")

def main():
    """Main function to generate all daemon benchmark plots."""
    script_dir = Path(__file__).parent
    project_dir = script_dir.parent
    assets_dir = project_dir / 'assets'
    
    assets_dir.mkdir(exist_ok=True)
    
    data = load_empirical_data()
    if not data:
        return
    
    print("Loaded empirical benchmark data")
    
    create_sequential_comparison_plot(data, assets_dir / 'daemon_vs_bash_comparison.png')
    create_performance_scaling_plot(data, assets_dir / 'daemon_performance_scaling.png')
    
    print("\nAll daemon benchmark plots generated successfully!")

if __name__ == '__main__':
    main()
